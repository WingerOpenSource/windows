#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod account;
mod app;
mod backend;
mod config;
mod consts;
#[cfg(not(windows))]
mod proton;
mod win;

use std::sync::{Arc, Mutex};
use wdps_ui::tr;

/// Silent launcher uninstall: removes shortcuts, the "Programs and Features"
/// entry and then the launcher folder itself (the game files are kept).
#[cfg(windows)]
fn run_uninstall() {
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let sm = std::path::PathBuf::from(appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Winger Dash");
        let _ = std::fs::remove_dir_all(sm);
    }
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        let _ = std::fs::remove_file(
            std::path::PathBuf::from(profile)
                .join("Desktop")
                .join("Winger Dash.lnk"),
        );
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new("reg")
            .args([
                "delete",
                "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\WingerDashLauncher",
                "/f",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let _ = std::fs::remove_file(dir.join("config.json"));
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                let d = dir.to_string_lossy().to_string();
                let _ = std::process::Command::new("cmd")
                    .args([
                        "/C",
                        &format!("ping -n 3 127.0.0.1 > nul & rmdir /s /q \"{d}\""),
                    ])
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn();
            }
        }
    }
}

/// Silent launcher uninstall: removes the menu entry, icon, settings and the launcher
/// binary. The game, its saves and Proton are kept. The folder itself only goes away when
/// it is empty, because the binary may be running from a shared one such as ~/Downloads.
#[cfg(not(windows))]
fn run_uninstall() {
    for file in wdps_ui::desktop::installed_files() {
        let _ = std::fs::remove_file(file);
    }
    let _ = std::fs::remove_file(config::config_path());
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::remove_file(&exe);
        if let Some(dir) = exe.parent() {
            let _ = std::fs::remove_dir(dir);
        }
    }
}

fn main() -> eframe::Result<()> {
    if std::env::args().any(|a| a == "--uninstall") {
        run_uninstall();
        return Ok(());
    }

    let shared = Arc::new(Mutex::new(backend::Shared::new()));
    {
        let mut s = shared.lock().unwrap();
        // The installer passes the language picked there.
        let picked = std::env::args()
            .find_map(|a| wdps_ui::i18n::Lang::from_code(a.strip_prefix("--lang=")?));
        if let Some(lang) = picked {
            s.cfg.language = Some(lang.code().to_owned());
            config::save(&s.cfg);
        }
        wdps_ui::i18n::set(s.cfg.lang());
    }

    // Single-instance guard over localhost; also yields CONNECT_ERR when the port is
    // occupied by an unrelated process that we cannot talk to.
    let mut connect_failed = false;
    let listener = match std::net::TcpListener::bind("127.0.0.1:47811") {
        Ok(l) => Some(l),
        Err(_) => {
            if backend::notify_existing_instance() {
                return Ok(());
            }
            connect_failed = true;
            None
        }
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1000.0, 640.0])
            .with_min_inner_size([1000.0, 640.0])
            .with_resizable(false)
            .with_decorations(false)
            .with_transparent(false)
            .with_title("Winger Dash")
            .with_app_id(wdps_ui::APP_ID)
            .with_icon(wdps_ui::app_icon()),
        ..Default::default()
    };

    eframe::run_native(
        "Winger Dash",
        options,
        Box::new(move |cc| {
            let ctx = cc.egui_ctx.clone();
            if connect_failed {
                let mut s = shared.lock().unwrap();
                s.error = Some(backend::AppError::new(
                    consts::errors::CONNECT_ERR,
                    tr!(
                        "Не удалось подключиться к 127.0.0.1:47811: порт занят другим процессом.",
                        "Could not connect to 127.0.0.1:47811: the port is used by another process."
                    ),
                ));
            }
            if let Some(l) = listener {
                backend::start_instance_server(l, shared.clone(), ctx.clone());
            }
            backend::start_monitor(shared.clone(), ctx.clone());
            Ok(Box::new(app::LauncherApp::new(cc, shared.clone())) as Box<dyn eframe::App>)
        }),
    )
}
