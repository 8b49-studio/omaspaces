use super::*;
use session::Tab;
wrap_display_handler! {
    struct Display {
        key: u64,
    }
    impl DisplayHandler {
        fn on_title_change(&self, _b: Option<&mut Browser>, title: Option<&CefString>) {
            let key = self.key;
            let title = title.map(|t| t.to_string());
            later(move |app| app.changed(key, None, title))
        }
        fn on_address_change(
            &self,
            _b: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            url: Option<&CefString>,
        ) {
            if frame.is_some_and(|f| f.is_main() != 0) {
                let key = self.key;
                let url = url.map(|t| t.to_string());
                later(move |app| app.changed(key, url, None))
            }
        }
    }
}
wrap_request_handler! {
    struct Recovery {
        key: u64,
    }
    impl RequestHandler {
        fn on_render_process_terminated(
            &self,
            _b: Option<&mut Browser>,
            _status: TerminationStatus,
            _code: i32,
            _err: Option<&CefString>,
        ) {
            let key = self.key;
            later(move |app| app.lost(key))
        }
    }
}
wrap_download_handler! {
    struct Downloads;
    impl DownloadHandler {
        fn can_download(
            &self,
            _b: Option<&mut Browser>,
            _url: Option<&CefString>,
            _method: Option<&CefString>,
        ) -> i32 {
            1
        }
        fn on_before_download(
            &self,
            _b: Option<&mut Browser>,
            _item: Option<&mut DownloadItem>,
            name: Option<&CefString>,
            callback: Option<&mut BeforeDownloadCallback>,
        ) -> i32 {
            if let Some(cb) = callback {
                cb.cont(name, 1);
                return 1;
            }
            0
        }
    }
}
wrap_life_span_handler! {
    struct Life {
        key: u64,
    }
    impl LifeSpanHandler {
        fn on_before_close(&self, _b: Option<&mut Browser>) {
            let key = self.key;
            later(move |app| app.close(key))
        }
        #[allow(clippy::too_many_arguments)]
        fn on_before_popup(
            &self,
            _b: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _id: i32,
            url: Option<&CefString>,
            _name: Option<&CefString>,
            _where: WindowOpenDisposition,
            gesture: i32,
            _features: Option<&PopupFeatures>,
            _info: Option<&mut WindowInfo>,
            _client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            _extra: Option<&mut Option<DictionaryValue>>,
            _no_js: Option<&mut i32>,
        ) -> i32 {
            if gesture != 0
                && let Some(url) = url
            {
                let url = url.to_string();
                if url.starts_with("https://") || url.starts_with("http://") {
                    later(move |app| app.open(&url))
                }
            }
            1
        }
    }
}
wrap_load_handler! {
    struct Loaded { key:u64, }
    impl LoadHandler {
        fn on_load_end(&self,_browser:Option<&mut Browser>,frame:Option<&mut Frame>,_status:i32){
            if frame.is_some_and(|f| f.is_main()!=0 && CefString::from(&f.url()).to_string()=="about:blank"){
                let key=self.key;
                later(move |app| app.start_page(key));
            }
        }
    }
}
wrap_client! {
    struct PageClient {
        key: u64,
    }
    impl Client {
        fn load_handler(&self)->Option<LoadHandler>{ Some(Loaded::new(self.key)) }
        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(Display::new(self.key))
        }
        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(Life::new(self.key))
        }
        fn request_handler(&self) -> Option<RequestHandler> {
            Some(Recovery::new(self.key))
        }
        fn download_handler(&self) -> Option<DownloadHandler> {
            Some(Downloads::new())
        }
    }
}
wrap_browser_view_delegate! {
    struct PageView {}
    impl ViewDelegate {}
    impl BrowserViewDelegate {
        fn browser_runtime_style(&self) -> RuntimeStyle {
            RuntimeStyle::ALLOY
        }
    }
}
pub fn browser(key: u64, url: &str) -> BrowserView {
    let view = browser_view_create(
        Some(&mut PageClient::new(key)),
        Some(&CefString::from(url)),
        Some(&BrowserSettings::default()),
        None,
        None,
        Some(&mut PageView::new()),
    )
    .unwrap();
    view.set_prefer_accelerators(1);
    view
}
fn action(id: i32) {
    later(move |app| {
        let key = app.active;
        let Some(t) = app.tabs.get(&key) else { return };
        let Some(b) = t.browser() else { return };
        let input = &app.controls.input;
        match id {
            1 => app.open("about:blank"),
            2 => app.close(key),
            3 => {
                input.request_focus();
                input.select_all(0);
            }
            4 => app.toggle(),
            12..=18 => app.configure(id),
            11 => {
                let _ = app.waiting();
            }
            5 | 6 => {
                let keys: Vec<_> = app.tabs.keys().copied().collect();
                let index = keys.iter().position(|k| *k == key).unwrap();
                app.select(keys[(index + if id == 5 { 1 } else { keys.len() - 1 }) % keys.len()]);
            }
            7 if input.is_read_only() == 0 => b.go_back(),
            8 if input.is_read_only() == 0 => b.go_forward(),
            9 if input.is_read_only() == 0 => b.reload(),
            10 if input.is_read_only() == 0 => {
                let mut url = CefString::from(&input.text()).to_string().trim().to_owned();
                if url.is_empty() {
                    return;
                }
                if !url.contains("://") && !url.starts_with("about:") {
                    url = if url.contains(char::is_whitespace)
                        || !(url.contains('.')
                            || url.starts_with("localhost")
                            || url.starts_with('['))
                    {
                        let query =
                            CefString::from(&uriencode(Some(&CefString::from(url.as_str())), 1))
                                .to_string();
                        format!(
                            "{}{query}",
                            preferences::ENGINES[app.controls.prefs.engine].1
                        )
                    } else {
                        format!("https://{url}")
                    }
                }
                if let Some(f) = b.main_frame() {
                    f.load_url(Some(&CefString::from(url.as_str())))
                }
                t.view.as_ref().unwrap().request_focus();
            }
            _ => (),
        }
    })
}
wrap_button_delegate! {
    struct ButtonAction {
        id: i32,
        key: u64,
    }
    impl ViewDelegate {}
    impl ButtonDelegate {
        fn on_button_pressed(&self, _b: Option<&mut Button>) {
            if self.key == 0 {
                action(self.id)
            } else {
                let k = self.key;
                later(move |app| app.select(k))
            }
        }
    }
}
wrap_textfield_delegate! {
    struct Address {}
    impl ViewDelegate {}
    impl TextfieldDelegate {
        fn on_key_event(&self, _field: Option<&mut Textfield>, event: Option<&KeyEvent>) -> i32 {
            if event.is_some_and(|e| e.windows_key_code == 13 && e.type_ == KeyEventType::RAWKEYDOWN) {
                action(10);
                return 1;
            }
            0
        }
    }
}
fn button(row: &Panel, title: &str, id: i32, key: u64) -> LabelButton {
    let b = label_button_create(
        Some(&mut ButtonAction::new(id, key)),
        Some(&CefString::from(title)),
    )
    .unwrap();
    b.set_accessible_name(Some(&CefString::from(title)));
    b.set_horizontal_alignment(HorizontalAlignment::CENTER);
    b.set_minimum_size(Some(&Size {
        width: 34,
        height: 32,
    }));
    b.set_maximum_size(Some(&Size {
        width: 185,
        height: 34,
    }));
    b.set_ink_drop_enabled(1);
    row.add_child_view(Some(&mut View::from(&b)));
    b
}
fn row(win: &Window) -> (Panel, BoxLayout) {
    let p = panel_create(None).unwrap();
    let layout = p
        .set_to_box_layout(Some(&BoxLayoutSettings {
            horizontal: 1,
            inside_border_horizontal_spacing: 10,
            inside_border_vertical_spacing: 6,
            between_child_spacing: 5,
            cross_axis_alignment: AxisAlignment::STRETCH,
            ..Default::default()
        }))
        .unwrap();
    win.add_child_view(Some(&mut View::from(&p)));
    (p, layout)
}
#[derive(Default)]
struct StripState {
    labels: Vec<(u64, String)>,
    buttons: Vec<LabelButton>,
    active: u64,
    mode: String,
    overflow: bool,
    width: i32,
}
pub struct Controls {
    pub window: Window,
    pub deck: Panel,
    pub input: Textfield,
    pub prefs: preferences::Preferences,
    pub settings_open: bool,
    settings: Vec<Panel>,
    options: Vec<(i32, LabelButton)>,
    body: Panel,
    sidebar: Panel,
    side_layout: BoxLayout,
    strip: Panel,
    strip_layout: BoxLayout,
    profile: String,
    control: LabelButton,
    nav: Panel,
    arrows: Vec<LabelButton>,
    pub palette: theme::Palette,
    cache: RefCell<StripState>,
}
impl Controls {
    fn new(win: &Window) -> Self {
        let layout = win
            .set_to_box_layout(Some(&BoxLayoutSettings {
                cross_axis_alignment: AxisAlignment::STRETCH,
                ..Default::default()
            }))
            .unwrap();
        let (strip, strip_layout) = row(win);
        let (nav, h) = row(win);
        let arrows = [
            (7, "←", "Back"),
            (8, "→", "Forward"),
            (9, "↻", "Reload · Ctrl R"),
        ]
        .map(|(id, text, hint)| {
            let b = button(&nav, text, id, 0);
            b.set_tooltip_text(Some(&CefString::from(hint)));
            b.set_accessible_name(Some(&CefString::from(hint)));
            b
        })
        .to_vec();
        let input = textfield_create(Some(&mut Address::new())).unwrap();
        input.set_accessible_name(Some(&CefString::from("Address")));
        input.set_placeholder_text(Some(&CefString::from("Search DuckDuckGo or enter a URL")));
        nav.add_child_view(Some(&mut View::from(&input)));
        h.set_flex_for_view(Some(&mut View::from(&input)), 1);
        let control = button(&nav, "Return to agent", 4, 0);
        let mut arrows = arrows;
        let gear = button(&nav, "⚙", 12, 0);
        gear.set_tooltip_text(Some(&CefString::from("Settings · Ctrl ,")));
        gear.set_accessible_name(Some(&CefString::from("Settings")));
        arrows.push(gear);
        let mut settings = Vec::new();
        let mut options = Vec::new();
        for (section, items) in [
            ("Settings", vec![(11, "Next waiting task"), (12, "Done")]),
            ("Appearance", vec![(13, "Tabs")]),
            (
                "Search engine",
                vec![(14, "DuckDuckGo"), (15, "Google"), (16, "Bing")],
            ),
            (
                "On startup",
                vec![(17, "New tab"), (18, "Use current page")],
            ),
        ] {
            let (line, _) = row(win);
            let heading = button(&line, section, 0, 0);
            heading.set_minimum_size(Some(&Size {
                width: 148,
                height: 32,
            }));
            heading.set_focusable(0);
            options.push((0, heading));
            for (id, name) in items {
                options.push((id, button(&line, &format!(" {name} "), id, 0)));
            }
            settings.push(line);
        }
        let (body, body_layout) = row(win);
        layout.set_flex_for_view(Some(&mut View::from(&body)), 1);
        let sidebar = panel_create(None).unwrap();
        let side_layout = sidebar
            .set_to_box_layout(Some(&BoxLayoutSettings {
                cross_axis_alignment: AxisAlignment::STRETCH,
                between_child_spacing: 4,
                ..Default::default()
            }))
            .unwrap();
        body.add_child_view(Some(&mut View::from(&sidebar)));
        let deck = panel_create(None).unwrap();
        deck.set_to_fill_layout();
        body.add_child_view(Some(&mut View::from(&deck)));
        body_layout.set_flex_for_view(Some(&mut View::from(&deck)), 1);
        for (id, k, shift) in [
            (1, 84, 0),
            (2, 87, 0),
            (3, 76, 0),
            (4, 82, 1),
            (11, 66, 1),
            (12, 188, 0),
            (13, 69, 1),
            (5, 9, 0),
            (6, 9, 1),
            (9, 82, 0),
        ] {
            win.set_accelerator(id, k, shift, 1, 0, 1);
        }
        let palette = theme::Palette::current();
        theme::watch(palette);
        let title = format!("OmaSpaces · {}", env::var("OMASPACES_PROFILE").unwrap());
        win.set_title(Some(&CefString::from(title.as_str())));
        let mut controls = Self {
            prefs: preferences::Preferences::load(),
            settings_open: false,
            settings,
            options,
            body,
            sidebar,
            side_layout,
            nav,
            arrows,
            palette,
            cache: RefCell::default(),
            window: win.clone(),
            deck,
            input,
            strip,
            strip_layout,
            profile: env::var("OMASPACES_PROFILE").unwrap(),
            control,
        };
        controls.style(palette);
        controls
    }
    pub fn style(&mut self, p: theme::Palette) {
        self.palette = p;
        p.apply(&self.window);
        self.strip.set_background_color(p.top);
        self.nav.set_background_color(p.panel);
        self.deck.set_background_color(p.bg);
        self.input
            .set_font_list(Some(&CefString::from("monospace, 14px")));
        for b in &self.arrows {
            self.decorate(b, false);
            b.set_background_color(p.panel);
            b.set_enabled_text_colors(p.highlight);
            b.set_font_list(Some(&CefString::from("monospace, 19px")));
        }
        self.decorate(&self.control, true);
        self.control
            .set_tooltip_text(Some(&CefString::from("Switch control · Ctrl Shift R")));
        self.apply_preferences();
    }
    pub fn apply_preferences(&self) {
        let p = self.palette;
        self.body.set_background_color(p.panel);
        self.sidebar.set_background_color(p.top);
        self.sidebar.set_visible(self.prefs.vertical as i32);
        self.strip.set_visible((!self.prefs.vertical) as i32);
        let engine = preferences::ENGINES[self.prefs.engine].0;
        self.input.set_placeholder_text(Some(&CefString::from(
            format!("Search {engine} or enter a URL").as_str(),
        )));
        for line in &self.settings {
            line.set_background_color(p.top);
            line.set_visible(self.settings_open as i32);
        }
        for (id, b) in &self.options {
            let selected = match id {
                13 => self.prefs.vertical,
                14..=16 => self.prefs.engine == (*id - 14) as usize,
                17 => self.prefs.startup.is_none(),
                18 => self.prefs.startup.is_some(),
                _ => false,
            };
            self.decorate(b, selected);
            if *id == 13 {
                b.set_tooltip_text(Some(&CefString::from("Switch tab layout · Ctrl Shift E")));
            }
            if *id == 0 {
                b.set_enabled_text_colors(p.highlight)
            } else if *id == 13 {
                b.set_text(Some(&CefString::from(if self.prefs.vertical {
                    " Tabs: Vertical "
                } else {
                    " Tabs: Horizontal "
                })));
            } else if *id == 18 {
                b.set_tooltip_text(Some(&CefString::from(
                    self.prefs
                        .startup
                        .as_deref()
                        .unwrap_or("Choose a regular web page"),
                )));
            }
        }
        *self.cache.borrow_mut() = Default::default();
    }
    fn decorate(&self, b: &LabelButton, selected: bool) {
        let p = self.palette;
        b.set_font_list(Some(&CefString::from(if selected {
            "monospace, Bold 13px"
        } else {
            "monospace, 13px"
        })));
        b.set_background_color(if selected { p.accent } else { p.top });
        b.set_enabled_text_colors(if selected { p.ink } else { p.fg });
    }
    pub fn draw(
        &self,
        tabs: &BTreeMap<u64, Tab>,
        display: &dyn Fn(u64) -> Option<String>,
        active: u64,
        mode: &str,
    ) {
        let tab = &tabs[&active];
        let busy = mode == "Take control" || mode == "Restore";
        self.input.set_read_only(busy as i32);
        if self.input.has_focus() == 0 {
            self.input
                .set_text(Some(&CefString::from(if tab.url == "about:blank" {
                    ""
                } else {
                    tab.url.as_str()
                })))
        }
        let width = self.window.size().width;
        let vertical = self.prefs.vertical;
        if self.settings_open {
            for (_, b) in self.options.iter().filter(|(id, _)| *id == 18) {
                b.set_enabled((tab.task == 0 && preferences::web_url(&tab.url)) as i32)
            }
        }
        let capacity = if vertical {
            ((self.window.size().height - if self.settings_open { 450 } else { 320 }) / 40)
                .clamp(1, 32) as usize
        } else {
            ((width - 390) / 156).clamp(1, 5) as usize
        };
        let extra = tabs.len() > capacity;
        let start = tabs
            .keys()
            .position(|k| *k == active)
            .unwrap()
            .saturating_sub(capacity / 2)
            .min(tabs.len().saturating_sub(capacity));
        let labels: Vec<_> = tabs
            .iter()
            .enumerate()
            .skip(start)
            .take(capacity)
            .map(|(index, (&key, t))| {
                let title = if t.title == "about:blank" || t.title.is_empty() {
                    &t.label
                } else {
                    &t.title
                };
                let alias = display(t.task);
                let title = alias.as_ref().unwrap_or(title);
                let icon = if t.task != 0 {
                    "◆".into()
                } else {
                    format!("{:02}", index + 1)
                };
                let limit = if width < 580 { 8 } else { 13 };
                (
                    key,
                    format!(
                        " {icon}  {} ",
                        title.chars().take(limit).collect::<String>()
                    ),
                )
            })
            .collect();
        let mut cache = self.cache.borrow_mut();
        let mode_changed = cache.mode != mode || cache.active == 0;
        if mode_changed {
            self.control.set_visible((!mode.is_empty()) as i32);
            let status = match mode {
                "Take control" => " ◆ Agent  ·  Take ",
                "Return to agent" => " ◇ You  ·  Return ",
                "Restore" => " ↻ Restore task ",
                _ => "",
            };
            self.control.set_text(Some(&CefString::from(status)));
            self.control
                .set_accessible_name(Some(&CefString::from(mode)));
            cache.mode = mode.into();
        }
        if cache.labels == labels && cache.overflow == extra && cache.width == width {
            if mode_changed {
                self.window.layout();
            }
            if cache.active != active {
                for ((key, _), b) in labels.iter().zip(&cache.buttons) {
                    self.decorate(b, *key == active);
                }
                cache.active = active;
            }
            return;
        }
        let (strip, layout) = if vertical {
            (&self.sidebar, &self.side_layout)
        } else {
            (&self.strip, &self.strip_layout)
        };
        self.strip.remove_all_child_views();
        self.sidebar.remove_all_child_views();
        let add = |text: &str, id, key, hint: &str| {
            let b = button(strip, text, id, key);
            self.decorate(&b, key == active);
            b.set_tooltip_text(Some(&CefString::from(hint)));
            b
        };
        let p = self.palette;
        if vertical || width >= 540 {
            let brand = add(
                if vertical || width >= 750 {
                    " ◈ OmaSpaces "
                } else {
                    "◈"
                },
                1,
                0,
                "OmaSpaces · New tab",
            );
            if vertical {
                brand.set_minimum_size(Some(&Size {
                    width: 166,
                    height: 34,
                }));
            }
            brand.set_font_list(Some(&CefString::from("monospace, Bold 15px")));
            brand.set_enabled_text_colors(p.highlight);
        }
        if extra {
            add("‹", 6, 0, "Previous tab");
        }
        cache.buttons = labels
            .iter()
            .map(|(key, name)| add(name, 0, *key, &tabs[key].title))
            .collect();
        if extra {
            add("›", 5, 0, "Next tab");
        }
        for (text, id, hint) in [
            ("×", 2, "Close active tab · Ctrl W"),
            ("+", 1, "New tab · Ctrl T"),
        ] {
            let text = if !vertical {
                text
            } else if id == 2 {
                "×  Close tab"
            } else {
                "+  New tab"
            };
            let b = add(text, id, 0, hint);
            b.set_font_list(Some(&CefString::from(if vertical {
                "monospace, 13px"
            } else {
                "monospace, 18px"
            })));
            b.set_enabled_text_colors(p.highlight);
        }
        let spacer = panel_create(None).unwrap();
        strip.add_child_view(Some(&mut View::from(&spacer)));
        spacer.set_background_color(p.top);
        layout.set_flex_for_view(Some(&mut View::from(&spacer)), 1);
        if vertical || width >= 640 {
            let label = format!(" ◉  {} ", self.profile.chars().take(12).collect::<String>());
            let profile = add(
                &label,
                12,
                0,
                &format!("Profile {} · Settings", self.profile),
            );
            profile.set_background_color(p.panel);
            profile.set_enabled_text_colors(p.sun);
        }
        cache.labels = labels;
        cache.active = active;
        cache.overflow = extra;
        cache.width = width;
        self.window.layout();
    }
}
wrap_window_delegate! {
    pub struct FrameDelegate {}
    impl ViewDelegate {
        fn preferred_size(&self, _v: Option<&mut View>) -> Size {
            Size {
                width: 1150,
                height: 760,
            }
        }
    }
    impl PanelDelegate {}
    impl WindowDelegate {
        fn window_runtime_style(&self) -> RuntimeStyle {
            RuntimeStyle::ALLOY
        }
        fn on_window_bounds_changed(&self,_w:Option<&mut Window>,_bounds:Option<&Rect>){
            later(|app|app.refresh());
        }
        fn on_theme_colors_changed(&self,_w:Option<&mut Window>,_chrome:i32){
            later(|app|app.retheme(app.controls.palette));
        }
        fn on_window_created(&self, window: Option<&mut Window>) {
            let win = window.unwrap();
            let _=WINDOW_START.set(std::time::Instant::now());
            let app = Shell::new(Controls::new(win));
            APP.with_borrow_mut(|s| *s = Some(app));
            win.show();
            later(|app| app.retheme(app.controls.palette));
            let listener = UnixListener::bind(env::var("OMASPACES_SOCKET").unwrap()).unwrap();
            thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    thread::spawn(|| serve(stream));
                }
            });
        }
        fn linux_window_properties(
            &self,
            _w: Option<&mut Window>,
            props: Option<&mut LinuxWindowProperties>,
        ) -> i32 {
            if let Some(p) = props {
                p.wayland_app_id = app_id();
                p.wm_class_name = app_id();
                p.wm_class_class = app_id();
            }
            1
        }
        fn on_accelerator(&self, _w: Option<&mut Window>, id: i32) -> i32 {
            action(id);
            1
        }
        fn can_resize(&self, _w: Option<&mut Window>) -> i32 {
            1
        }
        fn can_maximize(&self, _w: Option<&mut Window>) -> i32 {
            1
        }
        fn can_minimize(&self, _w: Option<&mut Window>) -> i32 {
            1
        }
        fn can_close(&self, _w: Option<&mut Window>) -> i32 {
            APP.with(|app| match app.try_borrow() {
                Ok(a) => a.as_ref().is_none_or(|s| {
                    s.tabs
                        .values()
                        .filter_map(|t| t.browser()?.host())
                        .all(|h| h.try_close_browser() != 0)
                }) as i32,
                Err(_) => 0,
            })
        }
        fn on_window_destroyed(&self, _w: Option<&mut Window>) {
            quit_message_loop()
        }
    }
}

// cef-rs 158 only writes borrowed strings back to output parameters.
fn app_id() -> CefString {
    let text: Vec<u16> = "omaspaces".encode_utf16().collect();
    let mut out = unsafe { std::mem::zeroed::<sys::cef_string_utf16_t>() };
    unsafe {
        sys::cef_string_utf16_set(text.as_ptr(), text.len(), &mut out, 1);
    }
    out.into()
}
