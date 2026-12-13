use cef::*;
use std::ptr::null_mut;

wrap_display_handler! {

    struct Display;
    impl DisplayHandler {
        fn on_title_change(&self, browser: Option<&mut Browser>, title: Option<&CefString>) {
            if let Some(window) = browser_view_get_for_browser(browser).and_then(|v| v.window()) {
                window.set_title(title);
                eprintln!("page title: {}", title.unwrap());
            }
        }
    }
}

wrap_life_span_handler! {

    struct Life;
    impl LifeSpanHandler {
        fn on_before_close(&self, _unused: Option<&mut Browser>) {
            quit_message_loop();
        }
    }
}

wrap_client! {

    struct Probe;
    impl Client {
        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(Display::new())
        }
        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(Life::new())
        }
    }
}

wrap_window_delegate! {

    struct FrameDelegate {
        page: BrowserView,
    }
    impl ViewDelegate {
        fn preferred_size(&self, _unused: Option<&mut View>) -> Size {
            Size {
                width: 680,
                height: 400,
            }
        }
    }
    impl PanelDelegate {}
    impl WindowDelegate {
        fn on_window_created(&self, win: Option<&mut Window>) {
            let win = win.unwrap();
            win.add_child_view(Some(&mut View::from(&self.page)));
            win.show();
        }
        fn can_close(&self, _unused: Option<&mut Window>) -> i32 {
            self.page
                .browser()
                .and_then(|b| b.host())
                .map_or(1, |h| h.try_close_browser())
        }
    }
}

wrap_browser_process_handler! {

    struct Host;
    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            let url = CefString::from(concat!(
                "data:text/html,<body>OmaSpaces<%2Fbody><script>",
                "requestAnimationFrame(()=>requestAnimationFrame(()=>",
                "document.title='OmaSpaces-CEF-'+document.body.clientWidth))<%2Fscript>"
            ));
            let view = browser_view_create(
                Some(&mut Probe::new()),
                Some(&url),
                Some(&BrowserSettings::default()),
                None,
                None,
                None,
            )
            .unwrap();
            window_create_top_level(Some(&mut FrameDelegate::new(view)));
        }
    }
}

wrap_app! {

    struct Shell;
    impl App {
        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(Host::new())
        }
    }
}

fn main() {
    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);
    let args = args::Args::new();
    let main = Some(args.as_main_args());
    let ret = execute_process(main, None, null_mut());
    if ret >= 0 {
        std::process::exit(ret)
    }
    let settings = Settings {
        root_cache_path: CefString::from(std::env::var("PROBE_ROOT").unwrap().as_str()),
        resources_dir_path: CefString::from("/usr/lib/cef"),
        locales_dir_path: CefString::from("/usr/lib/cef/locales"),
        ..Default::default()
    };
    assert_eq!(settings.no_sandbox, 0);
    assert_eq!(
        initialize(main, Some(&settings), Some(&mut Shell::new()), null_mut()),
        1
    );
    run_message_loop();
    shutdown();
}
