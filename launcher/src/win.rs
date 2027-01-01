//! Platform specific helpers (Win32 and Linux): process monitoring, killing, window fixing and disk info.

use std::path::Path;

/// Returns PIDs of all processes whose executable name matches (case-insensitive).
#[cfg(windows)]
pub fn find_pids_by_name(exe_name: &str) -> Vec<u32> {
    use std::mem::size_of;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };

    let mut pids = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap.is_null() || snap == INVALID_HANDLE_VALUE {
            return pids;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                let end = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..end]);
                if name.eq_ignore_ascii_case(exe_name) {
                    pids.push(entry.th32ProcessID);
                }
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    pids
}

#[cfg(not(windows))]
pub fn find_pids_by_name(exe_name: &str) -> Vec<u32> {
    // Proton needs a while before the game process appears, so its wrapper counts too.
    let mut pids: Vec<u32> = LAUNCHED.lock().unwrap().iter().copied().collect();
    for pid in all_pids() {
        let Ok(cmdline) = std::fs::read(format!("/proc/{pid}/cmdline")) else {
            continue;
        };
        if is_wine_process(&cmdline, exe_name) && !pids.contains(&pid) {
            pids.push(pid);
        }
    }
    pids
}

/// PID of the Proton wrapper started by this launcher, while it is alive.
#[cfg(not(windows))]
static LAUNCHED: std::sync::Mutex<Option<u32>> = std::sync::Mutex::new(None);

#[cfg(not(windows))]
pub fn set_launched(pid: Option<u32>) {
    *LAUNCHED.lock().unwrap() = pid;
}

#[cfg(not(windows))]
fn all_pids() -> Vec<u32> {
    std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.parse().ok())
        .collect()
}

/// Wine processes carry the Windows path of their executable in argv[0].
#[cfg(not(windows))]
fn is_wine_process(cmdline: &[u8], exe_name: &str) -> bool {
    let argv0 = cmdline.split(|&b| b == 0).next().unwrap_or_default();
    String::from_utf8_lossy(argv0)
        .rsplit(['/', '\\'])
        .next()
        .is_some_and(|name| name.eq_ignore_ascii_case(exe_name))
}

/// Parent PID from /proc/PID/stat; the process name in parentheses may contain anything.
#[cfg(not(windows))]
fn parent_pid(stat: &str) -> Option<u32> {
    stat.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok()
}

/// Forcefully kills a process tree (taskkill /F /T /PID, or SIGKILL on Linux).
pub fn kill_pid_tree(pid: u32) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new("taskkill")
            .args(["/F", "/T", "/PID", &pid.to_string()])
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
    #[cfg(not(windows))]
    {
        let parents: Vec<(u32, u32)> = all_pids()
            .into_iter()
            .filter_map(|p| {
                let stat = std::fs::read_to_string(format!("/proc/{p}/stat")).ok()?;
                Some((p, parent_pid(&stat)?))
            })
            .collect();
        let mut tree = vec![pid];
        let mut i = 0;
        while i < tree.len() {
            let parent = tree[i];
            tree.extend(parents.iter().filter(|(_, pp)| *pp == parent).map(|(p, _)| *p));
            i += 1;
        }
        for p in tree {
            unsafe {
                libc::kill(p as libc::pid_t, libc::SIGKILL);
            }
        }
    }
}

/// Kills every running instance of the game (by image name, case-insensitive).
pub fn kill_all_game_processes() {
    for pid in find_pids_by_name(crate::consts::GAME_EXE_NAME) {
        kill_pid_tree(pid);
    }
}

/// Returns (available bytes to the caller, total bytes) for the volume containing `path`.
pub fn disk_space(path: &Path) -> Option<(u64, u64)> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

        let mut probe = path.to_path_buf();
        while !probe.exists() {
            if !probe.pop() {
                return None;
            }
        }
        let wide: Vec<u16> = probe.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut free = 0u64;
        let mut total = 0u64;
        let ok = unsafe {
            GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, &mut total, std::ptr::null_mut())
        };
        if ok != 0 {
            Some((free, total))
        } else {
            None
        }
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::ffi::OsStrExt;

        let mut probe = path.to_path_buf();
        while !probe.exists() {
            if !probe.pop() {
                return None;
            }
        }
        let c_path = std::ffi::CString::new(probe.as_os_str().as_bytes()).ok()?;
        unsafe {
            let mut st: libc::statvfs = std::mem::zeroed();
            if libc::statvfs(c_path.as_ptr(), &mut st) != 0 {
                return None;
            }
            let block = st.f_frsize as u64;
            Some((st.f_bavail as u64 * block, st.f_blocks as u64 * block))
        }
    }
}

/// True if the drive is a fixed or removable local disk (skips CD-ROM and network drives).
#[cfg(windows)]
pub fn is_local_disk(root: &str) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;
    let wide: Vec<u16> = std::ffi::OsStr::new(root)
        .encode_wide()
        .chain(Some(0))
        .collect();
    let kind = unsafe { GetDriveTypeW(wide.as_ptr()) };
    kind == DRIVE_FIXED || kind == DRIVE_REMOVABLE
}

/// Applies the launch flags to the game window while the game process is alive.
/// Runs on a background thread. `pids` are game PIDs observed at launch.
pub fn run_window_watchdog(
    pids: Vec<u32>,
    noboarder: bool,
    fixwindow: bool,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
) {
    #[cfg(windows)]
    {
        if !noboarder && !fixwindow {
            return;
        }
        use std::sync::atomic::Ordering;
        use std::thread::sleep;
        use std::time::{Duration, Instant};
        use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT, TRUE};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            EnumWindows, GetSystemMetrics, GetWindowLongW, GetWindowRect, GetWindowTextLengthW,
            GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetWindowLongW, SetWindowPos,
            ShowWindow, GWL_STYLE, HWND_TOP, SM_CXSCREEN, SM_CYSCREEN, SWP_FRAMECHANGED,
            SWP_SHOWWINDOW, SW_RESTORE, WS_CAPTION, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP,
            WS_SYSMENU, WS_THICKFRAME, WS_VISIBLE,
        };

        unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> TRUE_BOOL {
            let out = &mut *(lparam as *mut Vec<(isize, u32)>);
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid != 0 && IsWindowVisible(hwnd) != 0 {
                out.push((hwnd as isize, pid));
            }
            TRUE
        }

        fn find_window(pids: &[u32]) -> Option<isize> {
            let mut all: Vec<(isize, u32)> = Vec::new();
            unsafe {
                EnumWindows(Some(enum_proc), &mut all as *mut _ as LPARAM);
            }
            let mut fallback = None;
            for (hwnd, pid) in all {
                if pids.contains(&pid) {
                    if fallback.is_none() {
                        fallback = Some(hwnd);
                    }
                    let len = unsafe { GetWindowTextLengthW(hwnd as HWND) };
                    if len > 0 {
                        return Some(hwnd);
                    }
                }
            }
            fallback
        }

        let deadline = Instant::now() + Duration::from_secs(40);
        let mut hwnd: Option<isize> = None;
        while hwnd.is_none() && Instant::now() < deadline && !stop.load(Ordering::Relaxed) {
            hwnd = find_window(&pids);
            if hwnd.is_none() {
                sleep(Duration::from_millis(250));
            }
        }
        let Some(hwnd) = hwnd else { return };
        let h = hwnd as HWND;

        if noboarder {
            unsafe {
                let w = GetSystemMetrics(SM_CXSCREEN);
                let hgt = GetSystemMetrics(SM_CYSCREEN);
                let style = GetWindowLongW(h, GWL_STYLE) as u32;
                let new_style = (style & !(WS_CAPTION | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_SYSMENU))
                    | WS_POPUP
                    | WS_VISIBLE;
                SetWindowLongW(h, GWL_STYLE, new_style as i32);
                SetWindowPos(h, HWND_TOP, 0, 0, w, hgt, SWP_FRAMECHANGED | SWP_SHOWWINDOW);
            }
        }

        if fixwindow {
            while !stop.load(Ordering::Relaxed) {
                unsafe {
                    let mut rect: RECT = std::mem::zeroed();
                    let has_rect = GetWindowRect(h, &mut rect) != 0;
                    let iconic = IsIconic(h) != 0;
                    let offscreen = has_rect
                        && (rect.left <= -20000
                            || rect.top <= -20000
                            || rect.right <= 50
                            || rect.bottom <= 50
                            || (rect.right - rect.left) < 50
                            || (rect.bottom - rect.top) < 50);
                    let screen_w = GetSystemMetrics(SM_CXSCREEN);
                    let screen_h = GetSystemMetrics(SM_CYSCREEN);
                    if iconic || offscreen {
                        let w = 1280.min(screen_w);
                        let hgt = 720.min(screen_h);
                        let x = (screen_w - w) / 2;
                        let y = (screen_h - hgt) / 2;
                        ShowWindow(h, SW_RESTORE);
                        SetWindowPos(
                            h,
                            HWND_TOP,
                            x,
                            y,
                            w,
                            hgt,
                            SWP_SHOWWINDOW | SWP_FRAMECHANGED,
                        );
                    } else if noboarder && (rect.right - rect.left != screen_w || rect.bottom - rect.top != screen_h) {
                        // Keep borderless mode fullscreen after the game touches its own size.
                        let w = screen_w;
                        let hgt = screen_h;
                        SetWindowPos(h, HWND_TOP, 0, 0, w, hgt, SWP_FRAMECHANGED);
                    }
                }
                sleep(Duration::from_millis(500));
            }
        }
    }
    #[cfg(not(windows))]
    {
        // The window jumping after Alt+Tab is a Windows problem: on Linux the window
        // manager restores it, so the flag is only passed to the game.
        let _ = (pids, fixwindow);
        if noboarder {
            if let Err(e) = make_game_fullscreen(&stop) {
                eprintln!("-noboarder: {e}");
            }
        }
    }
}

/// Waits for the game's X11 (XWayland) window and asks the window manager to make it
/// fullscreen, which also removes the frame.
#[cfg(not(windows))]
fn make_game_fullscreen(
    stop: &std::sync::atomic::AtomicBool,
) -> Result<(), Box<dyn std::error::Error>> {
    use std::time::{Duration, Instant};
    use x11rb::connection::Connection as _;
    use x11rb::protocol::xproto::{AtomEnum, ClientMessageEvent, ConnectionExt, EventMask};

    let (conn, screen) = x11rb::connect(None)?;
    let root = conn.setup().roots[screen].root;
    let atom = |name: &str| -> Result<u32, Box<dyn std::error::Error>> {
        Ok(conn.intern_atom(false, name.as_bytes())?.reply()?.atom)
    };
    let client_list = atom("_NET_CLIENT_LIST")?;
    let wm_pid = atom("_NET_WM_PID")?;
    let wm_state = atom("_NET_WM_STATE")?;
    let fullscreen = atom("_NET_WM_STATE_FULLSCREEN")?;
    const STATE_ADD: u32 = 1;

    // The very first start also creates the Proton prefix.
    let deadline = Instant::now() + Duration::from_secs(180);
    while Instant::now() < deadline && !stop.load(std::sync::atomic::Ordering::Relaxed) {
        let pids = find_pids_by_name(crate::consts::GAME_EXE_NAME);
        let list = conn
            .get_property(false, root, client_list, AtomEnum::WINDOW, 0, u32::MAX)?
            .reply()?;
        for window in list.value32().into_iter().flatten() {
            // Windows may disappear between the two requests.
            let Ok(prop) = conn
                .get_property(false, window, wm_pid, AtomEnum::CARDINAL, 0, 1)?
                .reply()
            else {
                continue;
            };
            let pid = prop.value32().and_then(|mut v| v.next());
            if pid.is_some_and(|p| pids.contains(&p)) {
                let event =
                    ClientMessageEvent::new(32, window, wm_state, [STATE_ADD, fullscreen, 0, 1, 0]);
                conn.send_event(
                    false,
                    root,
                    EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
                    event,
                )?
                // Wait for the server: closing the connection right away may drop the event.
                .check()?;
                return Ok(());
            }
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    Ok(())
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    #[test]
    fn recognises_the_game_but_not_programs_that_mention_it() {
        let exe = "Winger Dash.exe";
        assert!(is_wine_process(b"Z:\\home\\me\\Winger Dash\\Winger Dash.exe\0-noboarder\0", exe));
        assert!(!is_wine_process(b"python3\0/x/proton\0/home/me/Winger Dash.exe\0", exe));
        assert!(!is_wine_process(b"", exe));
    }

    #[test]
    fn parses_parent_pid() {
        assert_eq!(parent_pid("42 (Winger) Dash.exe) S 7 42 42 0"), Some(7));
    }

    #[test]
    fn kills_children_too() {
        let mut child = std::process::Command::new("sh")
            .args(["-c", "sleep 61.5 & wait"])
            .spawn()
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let id = child.id();
        let kids: Vec<u32> = all_pids()
            .into_iter()
            .filter(|p| {
                std::fs::read_to_string(format!("/proc/{p}/stat"))
                    .ok()
                    .and_then(|s| parent_pid(&s))
                    == Some(id)
            })
            .collect();
        assert_eq!(kids.len(), 1);
        kill_pid_tree(id);
        child.wait().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let cmdline = std::fs::read(format!("/proc/{}/cmdline", kids[0])).unwrap_or_default();
        assert!(cmdline.is_empty());
    }
}

// Alias to keep the extern "system" signature readable: BOOL is i32.
#[cfg(windows)]
#[allow(non_camel_case_types)]
type TRUE_BOOL = i32;
