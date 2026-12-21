#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod captcha;
mod dt_crud;
mod dt_dispatch;
mod dt_gear_plan;
mod dt_http;
mod dt_manager;
mod dt_manager_ops;
mod dt_model;
mod dt_parser;
mod dt_snapshot;
mod hub;
mod shard_pool;
mod store;
mod viewer_proc;
mod win32;
mod winhttp;

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;

use crate::dt_http::start_http_server;
use crate::dt_manager::DtManager;
use crate::store::layout;
use crate::win32::{tray, util};

fn install_panic_hook(base_dir: PathBuf) {
    std::panic::set_hook(Box::new(move |info| {
        let log_dir = base_dir.join("logs");
        let _ = fs::create_dir_all(&log_dir);
        if let Ok(mut f) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(log_dir.join("qltk_panic.log"))
        {
            let _ = writeln!(f, "[PANIC] {}", info);
        }
    }));
}

fn resolve_base_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if dir.join("game").is_dir() || dir.join("data").is_dir() {
                return dir.to_path_buf();
            }
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let headless = args.iter().any(|a| a == "--headless" || a == "--daemon");
    let base_dir = resolve_base_dir();
    install_panic_hook(base_dir.clone());

    let (mutex_h, acquired) = util::acquire_single_instance("Local\\ModXHTeamAutoWinDT_Instance");
    if !acquired {
        if !headless {
            if let Ok(url) = fs::read_to_string(base_dir.join("data").join("ui.url")) {
                let u = url.trim();
                if !u.is_empty() {
                    util::open_app_window(u);
                }
            }
        }
        return;
    }

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("tokio runtime");

    let (mgr, http_port) = rt.block_on(async {
        let hub_port = pick_free_port(20286);
        let mgr = DtManager::new(base_dir.clone(), hub_port);
        let _ = mgr.hub.start(mgr.clone()).await;
        mgr.start_background_loop();
        let http_port = start_http_server(mgr.clone(), 20285)
            .await
            .expect("HTTP server failed");
        (mgr, http_port)
    });

    let url = format!("http://127.0.0.1:{}", http_port);
    if headless {
        rt.block_on(async {
            let mut iv = tokio::time::interval(std::time::Duration::from_millis(200));
            loop {
                tokio::select! {
                    _ = iv.tick() => {
                        if tray::is_quit_requested() {
                            break;
                        }
                    }
                    res = tokio::signal::ctrl_c() => {
                        if res.is_ok() {
                            break;
                        }
                        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                    }
                }
            }
        });
        mgr.shutdown();
        util::release_single_instance(mutex_h);
        return;
    }

    // Extract icon for tray if needed
    let icon_path = base_dir.join("data").join("app.ico");
    if !icon_path.is_file() && !layout::APP_ICON_BYTES.is_empty() {
        let _ = fs::create_dir_all(base_dir.join("data"));
        let _ = fs::write(&icon_path, layout::APP_ICON_BYTES);
    }

    util::open_app_window(&url);
    let url_open = url.clone();
    let mgr_stop = mgr.clone();
    let mgr_quit = mgr.clone();
    tray::run_tray_loop(tray::TrayCallbacks {
        tooltip: layout::tray_tooltip_text(http_port as i32),
        open_ui_label: layout::tray_open_label().to_string(),
        icon_path: icon_path.to_string_lossy().to_string(),
        on_open_ui: Arc::new(move || {
            util::open_app_window(&url_open);
        }),
        on_open_web_ui: None,
        on_stop_all: Arc::new(move || {
            mgr_stop.stop_all(false);
        }),
        on_quit: Arc::new(move || {
            mgr_quit.shutdown();
        }),
    });
    util::release_single_instance(mutex_h);
}

fn pick_free_port(base: u16) -> u16 {
    for p in base..=base.saturating_add(40) {
        if std::net::TcpListener::bind(("127.0.0.1", p)).is_ok() {
            return p;
        }
    }
    0
}
