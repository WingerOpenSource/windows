//! Windows specific helpers: process monitoring, killing, window fixing and disk info.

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
pub fn find_pids_by_name(_exe_name: &str) -> Vec<u32> {
    Vec::new()
}

/// Forcefully kills a process tree (taskkill /F /T /PID).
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
        let _ = std::process::Command::new("kill")
            .args(["-9", &pid.to_string()])
            .status();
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
        let _ = path;
        None
    }
}

/// True if the drive is a fixed or removable local disk (skips CD-ROM and network drives).
pub fn is_local_disk(root: &str) -> bool {
    #[cfg(windows)]
    {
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
    #[cfg(not(windows))]
    {
        let _ = root;
        true
    }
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
        let _ = (pids, noboarder, fixwindow, stop);
    }
}

// Alias to keep the extern "system" signature readable: BOOL is i32.
#[cfg(windows)]
#[allow(non_camel_case_types)]
type TRUE_BOOL = i32;
