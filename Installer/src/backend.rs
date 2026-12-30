//! Installer backend: tasks, shortcuts, registry entries and uninstall support.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use crate::payload;

pub const APP_NAME: &str = "Winger Dash Launcher";
pub const EXE_NAME: &str = "WingerDashLauncher.exe";

#[derive(Clone, Debug)]
pub struct Task {
    pub title: String,
    pub detail: String,
    pub fraction: f32,
    pub cancel: Arc<AtomicBool>,
}

#[derive(Clone, Debug)]
pub struct Shared {
    pub dir: PathBuf,
    pub desktop_shortcut: bool,
    pub launch_after: bool,
    pub task: Option<Task>,
    pub error: Option<String>,
    pub done: bool,
    pub installing: bool,
    pub uninstalling: bool,
}

impl Shared {
    pub fn new() -> Self {
        Self {
            dir: default_install_dir(),
            desktop_shortcut: true,
            launch_after: true,
            task: None,
            error: None,
            done: false,
            installing: false,
            uninstalling: false,
        }
    }
}

/// %LOCALAPPDATA%\Programs\Winger Dash
pub fn default_install_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir());
    base.join("Programs").join("Winger Dash")
}

pub fn exe_path(dir: &Path) -> PathBuf {
    dir.join(EXE_NAME)
}

pub fn start_menu_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .map(|p| p.join("Microsoft").join("Windows").join("Start Menu").join("Programs").join("Winger Dash"))
}

pub fn desktop_path() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .map(|p| p.join("Desktop"))
}

pub fn uninstall_reg_path() -> &'static str {
    "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\WingerDashLauncher"
}

pub fn update_task(shared: &Arc<Mutex<Shared>>, ctx: &egui::Context, f: impl FnOnce(&mut Task)) {
    {
        let mut s = shared.lock().unwrap();
        if let Some(t) = s.task.as_mut() {
            f(t);
        }
    }
    ctx.request_repaint();
}

pub fn start_install(shared: Arc<Mutex<Shared>>, ctx: egui::Context) {
    {
        let mut s = shared.lock().unwrap();
        if s.task.is_some() || s.done {
            return;
        }
        s.error = None;
        if !payload::is_valid_payload(payload::LAUNCHER_EXE) {
            s.error = Some(
                "Р’ СѓСЃС‚Р°РЅРѕРІС‰РёРє РЅРµ РІСЃС‚СЂРѕРµРЅ Р»Р°СѓРЅС‡РµСЂ. РЎРєР°С‡Р°Р№С‚Рµ WingerDashSetup.exe РёР· СЂРµР»РёР·Р° РЅР° GitHub."
                    .to_owned(),
            );
            s.installing = false;
            ctx.request_repaint();
            return;
        }
        s.task = Some(Task {
            title: "РџРѕРґРіРѕС‚РѕРІРєР°вЂ¦".into(),
            detail: String::new(),
            fraction: 0.0,
            cancel: Arc::new(AtomicBool::new(false)),
        });
    }
    ctx.request_repaint();

    let shared2 = shared.clone();
    std::thread::spawn(move || {
        let dir = { shared2.lock().unwrap().dir.clone() };
        let desktop = { shared2.lock().unwrap().desktop_shortcut };

        let result: Result<(), String> = (|| {
            let steps = 5.0;
            update_task(&shared2, &ctx, |t| {
                t.title = "РЎРѕР·РґР°РЅРёРµ РїР°РїРєРёвЂ¦".into();
                t.detail = dir.display().to_string();
                t.fraction = 0.05;
            });
            std::thread::sleep(std::time::Duration::from_millis(240));
            fs::create_dir_all(&dir).map_err(|e| {
                format!("РќРµ СѓРґР°Р»РѕСЃСЊ СЃРѕР·РґР°С‚СЊ РїР°РїРєСѓ {}: {e}", dir.display())
            })?;

            update_task(&shared2, &ctx, |t| {
                t.title = "РљРѕРїРёСЂРѕРІР°РЅРёРµ С„Р°Р№Р»РѕРІ Р»Р°СѓРЅС‡РµСЂР°вЂ¦".into();
                t.detail = exe_path(&dir).display().to_string();
                t.fraction = 1.0 / steps;
            });
            std::thread::sleep(std::time::Duration::from_millis(260));
            payload::write_payload(&exe_path(&dir)).map_err(|e| {
                format!("РќРµ СѓРґР°Р»РѕСЃСЊ Р·Р°РїРёСЃР°С‚СЊ С„Р°Р№Р»: {e}")
            })?;

            update_task(&shared2, &ctx, |t| {
                t.title = "РЎРѕР·РґР°РЅРёРµ СЏСЂР»С‹РєРѕРІвЂ¦".into();
                t.detail = "РњРµРЅСЋ В«РџСѓСЃРєВ»".into();
                t.fraction = 2.0 / steps;
            });
            std::thread::sleep(std::time::Duration::from_millis(260));
            if let Some(sm) = start_menu_dir() {
                create_shortcut(&sm.join("Winger Dash.lnk"), &exe_path(&dir), "Winger Dash")?;
                create_shortcut(
                    &sm.join("РЈРґР°Р»РёС‚СЊ Winger Dash.lnk"),
                    &exe_path(&dir),
                    "Winger Dash",
                )?;
            }
            if desktop {
                update_task(&shared2, &ctx, |t| {
                    t.title = "РЎРѕР·РґР°РЅРёРµ СЏСЂР»С‹РєР° РЅР° СЂР°Р±РѕС‡РµРј СЃС‚РѕР»РµвЂ¦".into();
                    t.detail = "Winger Dash.lnk".into();
                    t.fraction = 3.0 / steps;
                });
                if let Some(dp) = desktop_path() {
                    create_shortcut(&dp.join("Winger Dash.lnk"), &exe_path(&dir), "Winger Dash")?;
                }
            }

            update_task(&shared2, &ctx, |t| {
                t.title = "Р РµРіРёСЃС‚СЂР°С†РёСЏ РІ СЃРёСЃС‚РµРјРµвЂ¦".into();
                t.detail = "В«РЈСЃС‚Р°РЅРѕРІРєР° Рё СѓРґР°Р»РµРЅРёРµ РїСЂРѕРіСЂР°РјРјВ»".into();
                t.fraction = 4.0 / steps;
            });
            std::thread::sleep(std::time::Duration::from_millis(260));
            write_registry(&dir)?;

            update_task(&shared2, &ctx, |t| {
                t.title = "Р—Р°РІРµСЂС€РµРЅРёРµ СѓСЃС‚Р°РЅРѕРІРєРёвЂ¦".into();
                t.detail = "Р“РѕС‚РѕРІРѕ".into();
                t.fraction = 1.0;
            });
            std::thread::sleep(std::time::Duration::from_millis(320));
            Ok(())
        })();

        let mut s = shared2.lock().unwrap();
        s.task = None;
        match result {
            Ok(()) => {
                s.done = true;
                s.installing = false;
                s.error = None;
            }
            Err(e) => {
                s.installing = false;
                s.error = Some(e);
            }
        }
        drop(s);
        ctx.request_repaint();
    });
}

/// Creates a .lnk via a temporary PowerShell script (no COM bindings needed).
fn create_shortcut(lnk: &Path, exe: &Path, name: &str) -> Result<(), String> {
    if let Some(parent) = lnk.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("РќРµ СѓРґР°Р»РѕСЃСЊ СЃРѕР·РґР°С‚СЊ РїР°РїРєСѓ {}: {e}", parent.display()))?;
    }
    let script = format!(
        "$ws = New-Object -ComObject WScript.Shell; $s = $ws.CreateShortcut('{}'); $s.TargetPath = '{}'; $s.WorkingDirectory = '{}'; $s.IconLocation = '{}'; $s.Description = '{}'; $s.Save()",
        ps(lnk),
        ps(exe),
        ps(exe.parent().unwrap_or(Path::new("."))),
        ps(exe),
        name.replace('\'', "''"),
    );
    let temp = std::env::temp_dir().join(format!("wdps-shortcut-{}.ps1", std::process::id()));
    fs::write(&temp, script).map_err(|e| format!("РќРµ СѓРґР°Р»РѕСЃСЊ Р·Р°РїРёСЃР°С‚СЊ СЃРєСЂРёРїС‚ СЏСЂР»С‹РєР°: {e}"))?;
    let out = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
            &temp.to_string_lossy(),
        ])
        .output()
        .map_err(|e| format!("РќРµ СѓРґР°Р»РѕСЃСЊ Р·Р°РїСѓСЃС‚РёС‚СЊ PowerShell РґР»СЏ СЏСЂР»С‹РєР°: {e}"))?;
    let _ = fs::remove_file(&temp);
    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "РќРµ СѓРґР°Р»РѕСЃСЊ СЃРѕР·РґР°С‚СЊ СЏСЂР»С‹Рє {}: {}",
            lnk.display(),
            String::from_utf16_lossy(
                &out.stderr
                    .chunks_exact(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .collect::<Vec<_>>()
            )
            .trim()
        ))
    }
}

fn ps(p: &Path) -> String {
    p.to_string_lossy().replace('\'', "''")
}

#[cfg(windows)]
fn write_registry(dir: &Path) -> Result<(), String> {
    use winreg::enums::*;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey(uninstall_reg_path())
        .map_err(|e| format!("РќРµ СѓРґР°Р»РѕСЃСЊ Р·Р°РїРёСЃР°С‚СЊ СЂРµРµСЃС‚СЂ: {e}"))?;
    let exe = exe_path(dir);
    let size_kb = fs::metadata(&exe).map(|m| (m.len() / 1024) as u32).unwrap_or(0);
    key.set_value("DisplayName", &APP_NAME)
        .map_err(|e| e.to_string())?;
    key.set_value("DisplayVersion", &"1.0")
        .map_err(|e| e.to_string())?;
    key.set_value("Publisher", &"WingerOpenSource")
        .map_err(|e| e.to_string())?;
    key.set_value("InstallLocation", &dir.to_string_lossy().to_string())
        .map_err(|e| e.to_string())?;
    key.set_value("DisplayIcon", &format!("{},0", exe.display()))
        .map_err(|e| e.to_string())?;
    key.set_value(
        "UninstallString",
        &format!("\"{}\" --uninstall", exe.display()),
    )
    .map_err(|e| e.to_string())?;
    key.set_value("QuietUninstallString", &format!("\"{}\" --uninstall", exe.display()))
        .map_err(|e| e.to_string())?;
    key.set_value("EstimatedSize", &size_kb).map_err(|e| e.to_string())?;
    key.set_value("NoModify", &1u32).map_err(|e| e.to_string())?;
    key.set_value("NoRepair", &1u32).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(not(windows))]
fn write_registry(_dir: &Path) -> Result<(), String> {
    Ok(())
}

pub fn uninstall_registry_cleanup() {
    #[cfg(windows)]
    {
        use winreg::enums::*;
        use winreg::RegKey;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let _ = hkcu.delete_subkey_all(uninstall_reg_path());
    }
}

/// Removes shortcuts and registry entries. The exe deletes its own folder via a delayed cmd.
pub fn finish_uninstall(dir: &Path) {
    if let Some(sm) = start_menu_dir() {
        let _ = fs::remove_dir_all(&sm);
    }
    if let Some(dp) = desktop_path() {
        let _ = fs::remove_file(dp.join("Winger Dash.lnk"));
    }
    uninstall_registry_cleanup();
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new("cmd")
            .args([
                "/C",
                "ping -n 3 127.0.0.1 > nul & rmdir /s /q",
                &dir.to_string_lossy(),
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = fs::remove_dir_all(dir);
    }
}
