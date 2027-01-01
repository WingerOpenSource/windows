//! Installer backend: tasks, shortcuts, registry entries and uninstall support.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use crate::payload;
use wdps_ui::{tr, trf};

pub const APP_NAME: &str = "Winger Dash Launcher";
#[cfg(windows)]
pub const EXE_NAME: &str = "WingerDashLauncher.exe";
#[cfg(not(windows))]
pub const EXE_NAME: &str = "WingerDashLauncher";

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
#[cfg(windows)]
pub fn default_install_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir());
    base.join("Programs").join("Winger Dash")
}

/// ~/.local/opt/winger-dash-launcher
#[cfg(not(windows))]
pub fn default_install_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join(".local/opt")
        .join(wdps_ui::APP_ID)
}

pub fn exe_path(dir: &Path) -> PathBuf {
    dir.join(EXE_NAME)
}

#[cfg(windows)]
pub fn start_menu_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .map(|p| p.join("Microsoft").join("Windows").join("Start Menu").join("Programs").join("Winger Dash"))
}

#[cfg(windows)]
pub fn desktop_path() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .map(|p| p.join("Desktop"))
}

#[cfg(windows)]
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
                tr!(
                    "В установщик не встроен лаунчер. Скачайте WingerDashSetup из релиза на GitHub.",
                    "The launcher is not embedded in this installer. Download WingerDashSetup from the GitHub release."
                )
                    .to_owned(),
            );
            s.installing = false;
            ctx.request_repaint();
            return;
        }
        s.task = Some(Task {
            title: tr!("Подготовка…", "Preparing…").into(),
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
                t.title = tr!("Создание папки…", "Creating the folder…").into();
                t.detail = dir.display().to_string();
                t.fraction = 0.05;
            });
            std::thread::sleep(std::time::Duration::from_millis(240));
            fs::create_dir_all(&dir).map_err(|e| {
                trf!("Не удалось создать папку {}: {e}", "Could not create the folder {}: {e}", dir.display())
            })?;

            update_task(&shared2, &ctx, |t| {
                t.title = tr!("Копирование файлов лаунчера…", "Copying launcher files…").into();
                t.detail = exe_path(&dir).display().to_string();
                t.fraction = 1.0 / steps;
            });
            std::thread::sleep(std::time::Duration::from_millis(260));
            payload::write_payload(&exe_path(&dir)).map_err(|e| {
                trf!("Не удалось записать файл: {e}", "Could not write the file: {e}")
            })?;

            update_task(&shared2, &ctx, |t| {
                t.title = tr!("Создание ярлыков…", "Creating shortcuts…").into();
                t.detail = if cfg!(windows) { tr!("Меню «Пуск»", "Start menu") } else { tr!("Меню приложений", "Application menu") }.into();
                t.fraction = 2.0 / steps;
            });
            std::thread::sleep(std::time::Duration::from_millis(260));
            #[cfg(windows)]
            {
                if let Some(sm) = start_menu_dir() {
                    create_shortcut(&sm.join("Winger Dash.lnk"), &exe_path(&dir), "Winger Dash", "")?;
                    // The uninstall shortcut is optional: install still succeeds if it fails.
                    let _ = create_shortcut(
                        &sm.join(tr!("Удалить Winger Dash.lnk", "Uninstall Winger Dash.lnk")),
                        &exe_path(&dir),
                        tr!("Удалить Winger Dash", "Uninstall Winger Dash"),
                        "--uninstall",
                    );
                }
                if desktop {
                    update_task(&shared2, &ctx, |t| {
                        t.title = tr!(
                            "Создание ярлыка на рабочем столе…",
                            "Creating a desktop shortcut…"
                        ).into();
                        t.detail = "Winger Dash.lnk".into();
                        t.fraction = 3.0 / steps;
                    });
                    if let Some(dp) = desktop_path() {
                        create_shortcut(&dp.join("Winger Dash.lnk"), &exe_path(&dir), "Winger Dash", "")?;
                    }
                }

                update_task(&shared2, &ctx, |t| {
                    t.title = tr!("Регистрация в системе…", "Registering the program…").into();
                    t.detail = tr!("«Установка и удаление программ»", "“Add or remove programs”").into();
                    t.fraction = 4.0 / steps;
                });
                std::thread::sleep(std::time::Duration::from_millis(260));
                write_registry(&dir)?;
            }
            #[cfg(not(windows))]
            create_desktop_entries(&exe_path(&dir), desktop)
                .map_err(|e| trf!("Не удалось создать ярлык: {e}", "Could not create the shortcut: {e}"))?;

            update_task(&shared2, &ctx, |t| {
                t.title = tr!("Завершение установки…", "Finishing the installation…").into();
                t.detail = tr!("Готово", "Done").into();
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

/// Adds the launcher to the application menu and, optionally, to the desktop.
#[cfg(not(windows))]
fn create_desktop_entries(exe: &Path, on_desktop: bool) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    use wdps_ui::desktop;

    let write = |path: &Path, data: &[u8]| {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, data)
    };
    write(&desktop::icon(), wdps_ui::LOGO_PNG)?;
    let entry = desktop::entry_contents(exe);
    write(&desktop::menu_entry(), entry.as_bytes())?;
    if let Some(path) = desktop::desktop_entry().filter(|_| on_desktop) {
        write(&path, entry.as_bytes())?;
        // Desktops only start entries that are marked as executable.
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

/// Creates a .lnk shortcut.
///
/// The primary path uses the native COM object `IShellLinkW` directly (no child
/// processes, full Unicode support for Russian names). PowerShell with
/// `-EncodedCommand` (UTF-16LE base64, immune to the system ANSI code page) is
/// kept only as a fallback.
#[cfg(windows)]
fn create_shortcut(lnk: &Path, exe: &Path, desc: &str, args: &str) -> Result<(), String> {
    if let Some(parent) = lnk.parent() {
        fs::create_dir_all(parent).map_err(|e| trf!("Не удалось создать папку {}: {e}", "Could not create the folder {}: {e}", parent.display()))?;
    }
    match create_shortcut_native(lnk, exe, desc, args) {
        Ok(()) => Ok(()),
        Err(native_err) => match create_shortcut_powershell(lnk, exe, desc, args) {
            Ok(()) => Ok(()),
            Err(ps_err) => Err(trf!(
                "Не удалось создать ярлык {}: {native_err}; {ps_err}",
                "Could not create the shortcut {}: {native_err}; {ps_err}",
                lnk.display()
            )),
        },
    }
}

#[cfg(windows)]
fn wide_os(s: &std::ffi::OsStr) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    s.encode_wide().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn chk_hr(hr: windows_sys::core::HRESULT, what: &str) -> Result<(), String> {
    if hr >= 0 {
        Ok(())
    } else {
        Err(format!("{what}: HRESULT 0x{:08X}", hr as u32))
    }
}

/// Releases a COM object on drop through IUnknown::Release (vtable slot 2).
#[cfg(windows)]
struct ComObj(*mut core::ffi::c_void);

#[cfg(windows)]
impl Drop for ComObj {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let vtbl = *(self.0 as *const *const ComVtbl);
                ((*vtbl).release)(self.0);
            }
        }
    }
}

#[cfg(windows)]
#[repr(C)]
struct ComVtbl {
    query_interface: usize,
    add_ref: usize,
    release: unsafe extern "system" fn(*mut core::ffi::c_void) -> u32,
}

/// IShellLinkW vtable (shobjidl_core.h); unused slots are placeholders.
#[cfg(windows)]
#[repr(C)]
struct IShellLinkWVtbl {
    query_interface: unsafe extern "system" fn(
        *mut core::ffi::c_void,
        *const windows_sys::core::GUID,
        *mut *mut core::ffi::c_void,
    ) -> i32,
    add_ref: usize,
    release: unsafe extern "system" fn(*mut core::ffi::c_void) -> u32,
    get_path: usize,
    get_id_list: usize,
    set_id_list: usize,
    get_description: usize,
    set_description: unsafe extern "system" fn(*mut core::ffi::c_void, *const u16) -> i32,
    get_working_directory: usize,
    set_working_directory: unsafe extern "system" fn(*mut core::ffi::c_void, *const u16) -> i32,
    get_arguments: usize,
    set_arguments: unsafe extern "system" fn(*mut core::ffi::c_void, *const u16) -> i32,
    get_hotkey: usize,
    set_hotkey: usize,
    get_show_cmd: usize,
    set_show_cmd: usize,
    get_icon_location: usize,
    set_icon_location: unsafe extern "system" fn(*mut core::ffi::c_void, *const u16, i32) -> i32,
    set_relative_path: usize,
    resolve: usize,
    set_path: unsafe extern "system" fn(*mut core::ffi::c_void, *const u16) -> i32,
}

/// IPersistFile vtable (objidl.h).
#[cfg(windows)]
#[repr(C)]
struct IPersistFileVtbl {
    query_interface: usize,
    add_ref: usize,
    release: unsafe extern "system" fn(*mut core::ffi::c_void) -> u32,
    get_class_id: usize,
    is_dirty: usize,
    load: usize,
    save: unsafe extern "system" fn(*mut core::ffi::c_void, *const u16, i32) -> i32,
    save_completed: usize,
    get_cur_file: usize,
}

#[cfg(windows)]
fn create_shortcut_native(lnk: &Path, exe: &Path, desc: &str, args: &str) -> Result<(), String> {
    use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
    unsafe {
        let init = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let result = create_shortcut_com(lnk, exe, desc, args);
        if init >= 0 {
            CoUninitialize();
        }
        result
    }
}

#[cfg(windows)]
fn create_shortcut_com(lnk: &Path, exe: &Path, desc: &str, args: &str) -> Result<(), String> {
    use std::ffi::OsStr;
    use windows_sys::core::GUID;
    use windows_sys::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};

    const CLSID_SHELL_LINK: GUID = GUID {
        data1: 0x0002_1401,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };
    const IID_ISHELL_LINK_W: GUID = GUID {
        data1: 0x0002_14F9,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };
    const IID_IPERSIST_FILE: GUID = GUID {
        data1: 0x0000_010B,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };

    let w_lnk = wide_os(lnk.as_os_str());
    let w_exe = wide_os(exe.as_os_str());
    let w_dir = wide_os(exe.parent().unwrap_or(Path::new(".")).as_os_str());
    let w_desc = wide_os(OsStr::new(desc));
    let w_args = wide_os(OsStr::new(args));

    unsafe {
        let mut link_raw: *mut core::ffi::c_void = std::ptr::null_mut();
        chk_hr(
            CoCreateInstance(
                &CLSID_SHELL_LINK,
                std::ptr::null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_ISHELL_LINK_W,
                &mut link_raw,
            ),
            "CoCreateInstance(ShellLink)",
        )?;
        if link_raw.is_null() {
            return Err(tr!("объект ShellLink не создан", "the ShellLink object was not created").to_owned());
        }
        let link = ComObj(link_raw);
        let vtbl = *(link.0 as *const *const IShellLinkWVtbl);
        chk_hr(((*vtbl).set_path)(link.0, w_exe.as_ptr()), "SetPath")?;
        chk_hr(
            ((*vtbl).set_working_directory)(link.0, w_dir.as_ptr()),
            "SetWorkingDirectory",
        )?;
        chk_hr(
            ((*vtbl).set_icon_location)(link.0, w_exe.as_ptr(), 0),
            "SetIconLocation",
        )?;
        chk_hr(
            ((*vtbl).set_description)(link.0, w_desc.as_ptr()),
            "SetDescription",
        )?;
        if !args.is_empty() {
            chk_hr(
                ((*vtbl).set_arguments)(link.0, w_args.as_ptr()),
                "SetArguments",
            )?;
        }

        let mut pf_raw: *mut core::ffi::c_void = std::ptr::null_mut();
        chk_hr(
            ((*vtbl).query_interface)(link.0, &IID_IPERSIST_FILE, &mut pf_raw),
            "QueryInterface(IPersistFile)",
        )?;
        if pf_raw.is_null() {
            return Err(tr!(
                "интерфейс IPersistFile не получен",
                "the IPersistFile interface was not obtained"
            ).to_owned());
        }
        let pf = ComObj(pf_raw);
        let pvtbl = *(pf.0 as *const *const IPersistFileVtbl);
        chk_hr(((*pvtbl).save)(pf.0, w_lnk.as_ptr(), 1), "IPersistFile::Save")?;
        Ok(())
    }
}

#[cfg(windows)]
fn base64_encode(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

/// Decodes console output of a child process (UTF-8 or the OEM code page).
#[cfg(windows)]
fn decode_console(bytes: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.trim().to_owned();
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Globalization::{MultiByteToWideChar, CP_OEMCP};
        let len = unsafe {
            MultiByteToWideChar(CP_OEMCP, 0, bytes.as_ptr(), bytes.len() as i32, std::ptr::null_mut(), 0)
        };
        if len > 0 {
            let mut buf = vec![0u16; len as usize];
            unsafe {
                MultiByteToWideChar(
                    CP_OEMCP,
                    0,
                    bytes.as_ptr(),
                    bytes.len() as i32,
                    buf.as_mut_ptr(),
                    len,
                );
            }
            return String::from_utf16_lossy(&buf).trim().to_owned();
        }
    }
    String::from_utf8_lossy(bytes).trim().to_owned()
}

#[cfg(windows)]
fn create_shortcut_powershell(lnk: &Path, exe: &Path, desc: &str, args: &str) -> Result<(), String> {
    let sq = |p: &Path| p.to_string_lossy().replace('\'', "''");
    let script = format!(
        "$ws = New-Object -ComObject WScript.Shell\r\n$s = $ws.CreateShortcut('{lnk}')\r\n$s.TargetPath = '{exe}'\r\n$s.WorkingDirectory = '{dir}'\r\n$s.IconLocation = '{exe},0'\r\n$s.Description = '{desc}'\r\n$s.Arguments = '{args}'\r\n$s.Save()\r\n",
        lnk = sq(lnk),
        exe = sq(exe),
        dir = sq(exe.parent().unwrap_or(Path::new("."))),
        desc = desc.replace('\'', "''"),
        args = args.replace('\'', "''"),
    );
    // -EncodedCommand takes base64 of UTF-16LE, so the system ANSI code page
    // cannot corrupt Russian text in the script.
    let utf16: Vec<u8> = script
        .encode_utf16()
        .flat_map(|u| u.to_le_bytes())
        .collect();
    let encoded = base64_encode(&utf16);
    let mut cmd = std::process::Command::new("powershell");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-EncodedCommand",
        &encoded,
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd
        .output()
        .map_err(|e| trf!("Не удалось запустить PowerShell: {e}", "Could not start PowerShell: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!("PowerShell: {}", decode_console(&out.stderr)))
    }
}

#[cfg(windows)]
fn write_registry(dir: &Path) -> Result<(), String> {
    use winreg::enums::*;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey(uninstall_reg_path())
        .map_err(|e| trf!("Не удалось записать реестр: {e}", "Could not write to the registry: {e}"))?;
    let exe = exe_path(dir);
    let size_kb = fs::metadata(&exe).map(|m| (m.len() / 1024) as u32).unwrap_or(0);
    key.set_value("DisplayName", &APP_NAME)
        .map_err(|e| e.to_string())?;
    key.set_value("DisplayVersion", &env!("CARGO_PKG_VERSION"))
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

#[cfg(windows)]
pub fn uninstall_registry_cleanup() {
    #[cfg(windows)]
    {
        use winreg::enums::*;
        use winreg::RegKey;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let _ = hkcu.delete_subkey_all(uninstall_reg_path());
    }
}

/// Removes the menu entry, icon and launcher. The folder is only removed when empty, so
/// nothing else the user keeps there is lost.
#[cfg(not(windows))]
pub fn finish_uninstall(dir: &Path) {
    for file in wdps_ui::desktop::installed_files() {
        let _ = fs::remove_file(file);
    }
    let _ = fs::remove_file(exe_path(dir));
    let _ = fs::remove_dir(dir);
}

/// Removes shortcuts and registry entries. The exe deletes its own folder via a delayed cmd.
#[cfg(windows)]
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
}
