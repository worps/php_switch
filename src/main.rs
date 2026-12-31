#![windows_subsystem = "windows"]

mod download;
mod php;
mod windows;

use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    cell::Cell,
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering},
};
use std::{env, fs, path::PathBuf, process::Command, sync::Arc};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    window::{Icon, WindowBuilder},
};
use tray_icon::{
    MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
};
use wry::{WebContext, WebViewBuilder, WebViewBuilderExtWindows};

const TITLE: &str = "PHP Switch · PHP 版本管理";

// Exercise the real WebView2 dialog without ever scheduling an elevated PATH update.
const UI_CHECK: &str = r#"(() => {
    if (!state.root || !$('nav') || (state.items.length && !$('.row.active'))) return false;
    let accepted = false;
    confirmAction('设为系统默认 PHP？', 'PATH', '确认启用', () => { accepted = true; });
    const modal = $('dialog');
    if (!modal.open) return false;
    $('#cancel').click();
    return !accepted && !pending && !modal.open && !modal.getClientRects().length;
})()"#;

#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
enum Request {
    Refresh,
    Activate { id: String },
    Xdebug { id: String, on: bool },
    Catalog { history: bool },
    Install { file: String },
    Folder { id: String },
    Ini { id: String },
    Terminal,
    Extension { name: String },
    Path { on: bool },
}

enum Msg {
    Show,
    Quit(bool),
    Response(Value),
    Progress(String),
}

struct Backend {
    cancel: Arc<AtomicBool>,
    root: PathBuf,
    packages: Vec<download::Package>,
    sender: EventLoopProxy<Msg>,
}

impl Backend {
    fn execute(&mut self, request: Request) -> Result<Value> {
        let root = &self.root;
        let message = match request {
            Request::Refresh => String::new(),
            Request::Activate { id } => {
                let status = windows::status(root, &id).context("无法读取系统 PATH，未切换版本")?;
                if !status.entries.is_empty() && !status.synced {
                    php::activate_with(root, &id, || windows::sync_path(root, Some(&id)))?;
                    "版本和系统 PATH 已更新，请重新打开外部终端和 IDE".into()
                } else {
                    php::activate(root, &id)?;
                    "已切换 PHP 版本".into()
                }
            }
            Request::Xdebug { id, on } => {
                php::xdebug(&php::target(root, &id)?, on)?;
                if on {
                    "Xdebug 已开启"
                } else {
                    "Xdebug 已关闭"
                }
                .into()
            }
            Request::Catalog { history } => {
                self.packages = download::catalog(history, &self.cancel)?;
                return Ok(json!({"packages":self.packages,"history":history}));
            }
            Request::Install { file } => {
                let package = self
                    .packages
                    .iter()
                    .find(|p| p.file == file)
                    .context("请刷新下载列表")?;
                let id = download::install(root, package, &self.cancel, |s| {
                    let _ = self.sender.send_event(Msg::Progress(s));
                })?;
                format!("安装完成：{id}")
            }
            Request::Folder { id } => {
                let dir = match id.as_str() {
                    "" => root.join("php"),
                    "bin" => root.join("bin"),
                    _ => php::target(root, &id)?,
                };
                windows::open(&dir.to_string_lossy())?;
                return Ok(json!({}));
            }
            Request::Ini { id } => {
                let ini = php::init_ini(&php::target(root, &id)?)?;
                let system = PathBuf::from(env::var_os("SystemRoot").context("缺少 SystemRoot")?);
                Command::new(system.join("System32/notepad.exe"))
                    .arg(ini)
                    .spawn()?;
                return Ok(json!({}));
            }
            Request::Extension { name } => {
                windows::extension(&name)?;
                return Ok(json!({}));
            }
            Request::Terminal => {
                windows::terminal(root)?;
                return Ok(json!({}));
            }
            Request::Path { on } => {
                if on {
                    let id = fs::read_to_string(root.join("bin/active.txt"))
                        .context("请先选择 PHP 版本")?;
                    php::inspect(&php::target(root, id.trim())?)?;
                    windows::sync_path(root, Some(id.trim()))?;
                } else {
                    windows::sync_path(root, None)?;
                }
                "系统 PATH 已更新，请重新打开终端和 IDE".into()
            }
        };
        let (items, active) = php::scan(root)?;
        let status = windows::status(root, &active).ok();
        Ok(json!({"items":items,"active":active,"root":root,
                "system":status.as_ref().map(|s|!s.entries.is_empty()),
                "pathEntries":status.as_ref().map(|s|&s.entries),
                "needsSync":status.is_some_and(|s|!s.entries.is_empty() && !s.synced),
                "message":message}))
    }
}

fn run() -> Result<()> {
    let exe = env::current_exe()?;
    let root = exe.parent().unwrap().to_path_buf();
    let arg = env::args().nth(1).unwrap_or_default();
    let self_test = arg == "--self-test";
    match arg.as_str() {
        "--enable-path" => {
            let id = env::args().nth(2).context("缺少目标 PHP 版本")?;
            return windows::change(&root, Some(&id));
        }
        "--disable-path" => return windows::change(&root, None),
        "--restart" => std::thread::sleep(std::time::Duration::from_millis(600)),
        "" | "--self-test" => {}
        _ => bail!("未知的启动参数"),
    }
    if !self_test && windows::restore_existing(TITLE) {
        return Ok(());
    }
    fs::create_dir_all(root.join("php"))?;
    fs::create_dir_all(root.join("bin"))?;
    ensure!(
        root.join("bin/php.exe").is_file(),
        "请将 bin\\php.exe 与 PHP Switch 一起解压到同一目录"
    );
    let event_loop = EventLoopBuilder::<Msg>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let test_proxy = proxy.clone();
    if self_test {
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_secs(30));
            std::process::exit(3);
        });
    }
    let icon = include_bytes!("../ui/app.rgba").to_vec();
    let window = WindowBuilder::new()
        .with_title(if self_test {
            "PHP Switch Self-test"
        } else {
            TITLE
        })
        .with_visible(!self_test)
        .with_window_icon(Some(Icon::from_rgba(icon.clone(), 64, 64)?))
        .with_inner_size(LogicalSize::new(1010., 660.))
        .with_min_inner_size(LogicalSize::new(800., 510.))
        .build(&event_loop)?;
    let menu = Menu::with_items(&[
        &MenuItem::with_id("open", "打开 PHP Switch", true, None),
        &PredefinedMenuItem::separator(),
        &MenuItem::with_id("restart", "重启程序", true, None),
        &MenuItem::with_id("quit", "退出", true, None),
    ])?;
    let tray = TrayIconBuilder::new()
        .with_tooltip("PHP Switch")
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_icon(tray_icon::Icon::from_rgba(icon, 64, 64)?)
        .build()?;
    let menu_proxy = proxy.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |e| {
        let _ = menu_proxy.send_event(match e.id.as_ref() {
            "quit" => Msg::Quit(false),
            "restart" => Msg::Quit(true),
            _ => Msg::Show,
        });
    })));
    let click_proxy = proxy.clone();
    TrayIconEvent::set_event_handler(Some(move |event| {
        if matches!(
            event,
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            }
        ) {
            let _ = click_proxy.send_event(Msg::Show);
        }
    }));
    let (tx, rx) = std::sync::mpsc::channel::<Request>();
    let cancel = Arc::new(AtomicBool::new(false));
    let worker_cancel = cancel.clone();
    let busy = Rc::new(Cell::new(false));
    let ipc_busy = busy.clone();
    let ipc_cancel = cancel.clone();
    let mut quit_after = None;
    std::thread::spawn(move || {
        let mut backend = Backend {
            root,
            packages: vec![],
            sender: proxy.clone(),
            cancel: worker_cancel,
        };
        for req in rx {
            let reply = backend
                .execute(req)
                .unwrap_or_else(|e| json!({"error":format!("{e:#}")}));
            if proxy.send_event(Msg::Response(reply)).is_err() {
                break;
            }
        }
    });
    let data = env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(env::temp_dir)
        .join("PHP-Switch/WebView");
    let mut context = WebContext::new(Some(data));
    let page = include_str!("../ui/index.html")
        .replace("/*STYLE*/", include_str!("../ui/style.css"))
        .replace("/*ICONS*/", include_str!("../ui/icons.js"))
        .replace("/*APP*/", include_str!("../ui/app.js"));
    let webview = WebViewBuilder::new_with_web_context(&mut context)
        .with_custom_protocol("phpswitch".into(), move |_, _| {
            wry::http::Response::builder()
                .header("Content-Type", "text/html; charset=utf-8")
                .header("Cache-Control", "no-store")
                .body(page.as_bytes().to_vec().into())
                .unwrap()
        })
        .with_url("phpswitch://localhost/")
        .with_navigation_handler(|s| {
            s == "http://phpswitch.localhost/" || s == "phpswitch://localhost/"
        })
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_default_context_menus(false)
        .with_browser_accelerator_keys(false)
        .with_devtools(false)
        .with_ipc_handler(move |req| {
            if req.body() == "cancel" {
                ipc_cancel.store(true, Ordering::Relaxed);
                return;
            }
            if !ipc_busy.get()
                && let Ok(command) = serde_json::from_str(req.body())
            {
                ipc_cancel.store(false, Ordering::Relaxed);
                ipc_busy.set(tx.send(command).is_ok());
            }
        })
        .build(&window)
        .context("界面初始化失败，请安装 Microsoft Edge WebView2 运行时")?;
    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => window.set_visible(false),
            Event::UserEvent(Msg::Show) => {
                window.set_visible(true);
                window.set_minimized(false);
                window.set_focus();
            }
            Event::UserEvent(Msg::Quit(restart)) => {
                if busy.get() {
                    quit_after = Some(restart);
                    cancel.store(true, Ordering::Relaxed);
                    return;
                }
                if restart && let Err(e) = Command::new(&exe).arg("--restart").spawn() {
                    windows::alert(&e.to_string());
                    return;
                }
                let _ = tray.set_visible(false);
                *flow = ControlFlow::Exit;
            }
            Event::UserEvent(Msg::Response(data)) => {
                busy.set(false);
                if let Some(restart) = quit_after.take() {
                    let _ = test_proxy.send_event(Msg::Quit(restart));
                    return;
                }
                if let Some(id) = data["active"].as_str() {
                    let _ = tray.set_tooltip(Some(format!("PHP Switch · {id}")));
                }
                if self_test {
                    let proxy = test_proxy.clone();
                    let script = format!("window.receive({data}); {UI_CHECK}");
                    let _ = webview.evaluate_script_with_callback(&script, move |s| {
                        if s != "true" {
                            std::process::exit(2);
                        }
                        let _ = proxy.send_event(Msg::Quit(false));
                    });
                } else {
                    let _ = webview.evaluate_script(&format!("window.receive({data})"));
                }
            }
            Event::UserEvent(Msg::Progress(s)) => {
                let _ = webview.evaluate_script(&format!("window.progress({})", json!(s)));
            }
            _ => {}
        }
    })
}

fn main() {
    if let Err(err) = run() {
        if env::args().nth(1).as_deref() == Some("--self-test") {
            eprintln!("{err:#}");
        } else {
            windows::alert(&format!("{err:#}"));
        }
        std::process::exit(1);
    }
}
