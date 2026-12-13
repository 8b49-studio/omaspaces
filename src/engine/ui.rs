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
wrap_client! {
    struct PageClient {
        key: u64,
    }
    impl Client {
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
            5 | 6 => {
                let keys: Vec<_> = app.tabs.keys().copied().collect();
                let index = keys.iter().position(|k| *k == key).unwrap();
                app.select(keys[(index + if id == 5 { 1 } else { keys.len() - 1 }) % keys.len()]);
            }
            7 if input.is_read_only() == 0 => b.go_back(),
            8 if input.is_read_only() == 0 => b.go_forward(),
            9 if input.is_read_only() == 0 => b.reload(),
            10 if input.is_read_only() == 0 => {
                let mut url = CefString::from(&input.text()).to_string();
                if !url.contains("://") && !url.starts_with("about:") {
                    url = format!("https://{url}")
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
    b.set_minimum_size(Some(&Size {
        width: 34,
        height: 30,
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
            inside_border_horizontal_spacing: 6,
            inside_border_vertical_spacing: 4,
            between_child_spacing: 5,
            cross_axis_alignment: AxisAlignment::STRETCH,
            ..Default::default()
        }))
        .unwrap();
    win.add_child_view(Some(&mut View::from(&p)));
    (p, layout)
}
pub struct Controls {
    pub window: Window,
    pub deck: Panel,
    pub input: Textfield,
    strip: Panel,
    control: LabelButton,
}
impl Controls {
    fn new(win: &Window) -> Self {
        let layout = win
            .set_to_box_layout(Some(&BoxLayoutSettings {
                cross_axis_alignment: AxisAlignment::STRETCH,
                ..Default::default()
            }))
            .unwrap();
        let (strip, _) = row(win);
        let (nav, h) = row(win);
        for (id, text) in [(7, "←"), (8, "→"), (9, "Reload")] {
            button(&nav, text, id, 0);
        }
        let input = textfield_create(Some(&mut Address::new())).unwrap();
        input.set_accessible_name(Some(&CefString::from("Address")));
        input.set_placeholder_text(Some(&CefString::from("Enter a web address")));
        nav.add_child_view(Some(&mut View::from(&input)));
        h.set_flex_for_view(Some(&mut View::from(&input)), 1);
        let control = button(&nav, "Return to agent", 4, 0);
        let deck = panel_create(None).unwrap();
        deck.set_to_fill_layout();
        win.add_child_view(Some(&mut View::from(&deck)));
        layout.set_flex_for_view(Some(&mut View::from(&deck)), 1);
        for (id, k, shift) in [
            (1, 84, 0),
            (2, 87, 0),
            (3, 76, 0),
            (4, 82, 1),
            (5, 9, 0),
            (6, 9, 1),
            (9, 82, 0),
        ] {
            win.set_accelerator(id, k, shift, 1, 0, 1);
        }
        Self {
            window: win.clone(),
            deck,
            input,
            strip,
            control,
        }
    }
    pub fn draw(&self, tabs: &BTreeMap<u64, Tab>, active: u64, mode: &str) {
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
        self.control.set_visible((!mode.is_empty()) as i32);
        self.control.set_text(Some(&CefString::from(mode)));
        self.control
            .set_accessible_name(Some(&CefString::from(mode)));
        self.strip.remove_all_child_views();
        if tabs.len() > 5 {
            button(&self.strip, "‹", 6, 0);
        }
        let start = tabs
            .keys()
            .position(|k| *k == active)
            .unwrap()
            .saturating_sub(2)
            .min(tabs.len().saturating_sub(5));
        for (&key, t) in tabs.iter().skip(start).take(5) {
            let name = if t.title == "about:blank" || t.title.is_empty() {
                &t.label
            } else {
                &t.title
            };
            let name = format!(
                "{}{}",
                if t.task != 0 { "◆ " } else { "" },
                name.chars().take(17).collect::<String>()
            );
            let b = button(&self.strip, &name, 0, key);
            if key == active {
                b.set_background_color(0xff285680);
                b.set_enabled_text_colors(0xffffffff)
            }
        }
        if tabs.len() > 5 {
            button(&self.strip, "›", 5, 0);
        }
        button(&self.strip, "+", 1, 0);
        button(&self.strip, "×", 2, 0);
        let title = format!("OmaSpaces · {}", env::var("OMASPACES_PROFILE").unwrap());
        self.window
            .set_title(Some(&CefString::from(title.as_str())));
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
        fn on_window_created(&self, window: Option<&mut Window>) {
            let win = window.unwrap();
            let _=WINDOW_START.set(std::time::Instant::now());
            let app = Shell::new(Controls::new(win));
            APP.with_borrow_mut(|s| *s = Some(app));
            win.show();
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
