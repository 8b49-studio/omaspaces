use cef::*;
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    env, fs,
    io::{BufRead, BufReader, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
#[path = "../page.rs"]
mod page;
#[path = "../engine/preferences.rs"]
mod preferences;
#[path = "../engine/session.rs"]
mod session;
#[path = "../engine/theme.rs"]
mod theme;
#[path = "../engine/ui.rs"]
mod ui;
use session::Shell;

static WINDOW_START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
type Answer = Result<Value, String>;
type Reply = mpsc::Sender<Answer>;
type Job = Box<dyn FnOnce() + Send>;
thread_local! {
 static APP:RefCell<Option<Shell>>=const{RefCell::new(None)};
 static PENDING:RefCell<BTreeMap<i32,(u64,Reply)>>=const{RefCell::new(BTreeMap::new())};
}

fn cancel_pending(key: u64) {
    PENDING.with_borrow_mut(|map| map.retain(|_, (page, _)| *page != key));
}
wrap_task! {
    struct Posted {
        job: Arc<Mutex<Option<Job>>>,
    }
    impl Task {
        fn execute(&self) {
            if let Some(job) = self.job.lock().unwrap().take() {
                job()
            }
        }
    }
}
fn post(job: impl FnOnce() + Send + 'static) {
    let mut task = Posted::new(Arc::new(Mutex::new(Some(Box::new(job)))));
    post_task(ThreadId::UI, Some(&mut task));
}
fn later(f: impl FnOnce(&mut Shell) + Send + 'static) {
    post(move || {
        APP.with_borrow_mut(|app| {
            if let Some(app) = app {
                f(app)
            }
        })
    })
}
fn call(f: impl FnOnce(&mut Shell, Reply) + Send + 'static) -> Answer {
    let (tx, rx) = mpsc::channel();
    later(move |app| f(app, tx));
    rx.recv_timeout(Duration::from_secs(15))
        .map_err(|_| "Browser closed or unresponsive".to_string())?
}
wrap_dev_tools_message_observer! {
    struct Observer;
    impl DevToolsMessageObserver {
        fn on_dev_tools_method_result(
            &self,
            _browser: Option<&mut Browser>,
            id: i32,
            success: i32,
            result: Option<&[u8]>,
        ) {
            if let Some((_, tx)) = PENDING.with_borrow_mut(|pending| pending.remove(&id)) {
                let result =
                    serde_json::from_slice::<Value>(result.unwrap_or(b"{}")).map_err(|e| e.to_string());
                let _ = tx.send(result.and_then(|v| {
                    if success != 0 {
                        Ok(v)
                    } else {
                        Err(v.to_string())
                    }
                }));
            }
        }
    }
}
fn handle(msg: Value) -> Answer {
    let op = msg["op"].as_str().unwrap_or("");
    if !matches!(
        op,
        "goto" | "snapshot" | "click" | "fill" | "ax" | "waitForSelector"
    ) {
        return call(move |app, tx| {
            let _ = tx.send(app.command(&msg));
        });
    }
    let start = msg.clone();
    let key = call(move |app, tx| {
        let _ = tx.send(app.begin(&start));
    })?;
    let tab = key[0].as_u64().unwrap();
    let generation = key[1].as_u64().unwrap();
    let output = page::run(&msg, |method, params| {
        let method = method.to_owned();
        call(move |app, tx| app.send(tab, generation, method, params, tx))
    });
    call(move |app, tx| {
        let _ = tx.send(app.complete(tab, generation, output));
    })
}
fn serve(mut stream: UnixStream) {
    let mut data = String::new();
    let _ = stream.set_read_timeout(Some(Duration::from_secs(20)));
    if BufReader::new(&stream).read_line(&mut data).is_err() {
        return;
    }
    let reply = match serde_json::from_str(&data)
        .map_err(|e| e.to_string())
        .and_then(handle)
    {
        Ok(v) => json!({"result":v}),
        Err(err) => json!({"error":err}),
    };
    let _ = writeln!(stream, "{reply}");
}
fn root() -> PathBuf {
    env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap()).join(".local/share"))
        .join("OmaSpaces/cef")
        .join(env::var("OMASPACES_PROFILE").unwrap())
}
wrap_browser_process_handler! {
    struct Host;
    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            window_create_top_level(Some(&mut ui::FrameDelegate::new()));
        }
    }
}
wrap_app! {
    struct Engine;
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
    let ret = execute_process(main, None, std::ptr::null_mut());
    if ret >= 0 {
        std::process::exit(ret)
    }
    let root = root();
    fs::create_dir_all(&root).unwrap();
    let lock = fs::File::create(root.join("window.lock")).unwrap();
    lock.try_lock().expect("profile in use");
    let socket = env::var("OMASPACES_SOCKET").unwrap();
    let _ = fs::remove_file(&socket);
    let settings = Settings {
        root_cache_path: CefString::from(root.to_str().unwrap()),
        cache_path: CefString::from(root.join("Default").to_str().unwrap()),
        resources_dir_path: CefString::from("/usr/lib/cef"),
        locales_dir_path: CefString::from("/usr/lib/cef/locales"),
        ..Default::default()
    };
    assert_eq!(settings.no_sandbox, 0);
    assert_eq!(
        initialize(
            main,
            Some(&settings),
            Some(&mut Engine::new()),
            std::ptr::null_mut()
        ),
        1
    );
    run_message_loop();
    let _ = fs::remove_file(PathBuf::from(&socket).with_extension("waiting"));
    let _ = fs::remove_file(socket);
    APP.with_borrow_mut(|app| *app = None);
    shutdown();
}
