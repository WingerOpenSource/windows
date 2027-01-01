//! Persistent launcher configuration stored next to the launcher executable
//! (or in %APPDATA%\WingerDash when the exe folder is read-only).
//! On Linux it lives in $XDG_CONFIG_HOME/WingerDash.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use wdps_ui::i18n::Lang;

use crate::consts::INSTALL_DIR_NAME;
use wdps_ui::trf;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Config {
    /// Install drive root, e.g. "C:\", or a folder such as "/mnt/games" on Linux.
    pub install_drive: String,
    /// Path of the game executable relative to the install folder.
    #[serde(default)]
    pub exe_rel: Option<String>,
    /// Launch flag -noboarder (borderless fullscreen window).
    #[serde(default)]
    pub flag_noboarder: bool,
    /// Launch flag -fixwindow (fixes window position after Alt+Tab).
    #[serde(default)]
    pub flag_fixwindow: bool,
    /// Show the account button in the top-left corner.
    #[serde(default = "default_true")]
    pub show_account_button: bool,
    /// Slowly drifting snow on the main screen background.
    #[serde(default = "default_true")]
    pub snow_enabled: bool,
    /// Interface language ("ru" / "en"); the system language when not chosen.
    #[serde(default)]
    pub language: Option<String>,
    /// Whether the beta-build welcome notice has already been shown.
    #[serde(default)]
    pub beta_notice_shown: bool,
}

fn default_true() -> bool {
    true
}

#[cfg(windows)]
fn default_install_root() -> String {
    "C:\\".to_owned()
}

#[cfg(not(windows))]
fn default_install_root() -> String {
    xdg_dir("XDG_DATA_HOME", ".local/share")
        .to_string_lossy()
        .into_owned()
}

/// XDG base directory; relative values are invalid and ignored, as the spec requires.
#[cfg(not(windows))]
fn xdg_dir(var: &str, fallback: &str) -> PathBuf {
    std::env::var_os(var)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/".into())).join(fallback)
        })
}

/// Launcher data: Proton builds, the game's prefix and the log.
#[cfg(not(windows))]
pub fn data_dir() -> PathBuf {
    xdg_dir("XDG_DATA_HOME", ".local/share").join("WingerDash")
}

/// Whether two install roots are the same place (Windows paths ignore case).
pub fn same_root(a: &str, b: &str) -> bool {
    if cfg!(windows) {
        a.eq_ignore_ascii_case(b)
    } else {
        a == b
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            install_drive: default_install_root(),
            exe_rel: None,
            flag_noboarder: false,
            flag_fixwindow: false,
            show_account_button: true,
            snow_enabled: true,
            language: None,
            beta_notice_shown: false,
        }
    }
}

impl Config {
    pub fn lang(&self) -> Lang {
        self.language
            .as_deref()
            .and_then(Lang::from_code)
            .unwrap_or_else(Lang::system)
    }

    pub fn install_dir(&self) -> PathBuf {
        PathBuf::from(&self.install_drive).join(INSTALL_DIR_NAME)
    }

    pub fn game_exe(&self) -> PathBuf {
        let dir = self.install_dir();
        match &self.exe_rel {
            Some(rel) => dir.join(rel),
            None => dir.join(crate::consts::GAME_EXE_NAME),
        }
    }

    pub fn is_installed(&self) -> bool {
        self.game_exe().is_file()
    }

    /// Launch arguments in the order shown in Settings.
    pub fn launch_args(&self) -> Vec<String> {
        let mut args = Vec::new();
        if self.flag_noboarder {
            args.push("-noboarder".to_owned());
        }
        if self.flag_fixwindow {
            args.push("-fixwindow".to_owned());
        }
        args
    }
}

#[cfg(not(windows))]
pub fn config_path() -> PathBuf {
    xdg_dir("XDG_CONFIG_HOME", ".config")
        .join("WingerDash")
        .join("config.json")
}

#[cfg(windows)]
pub fn config_path() -> PathBuf {
    let local = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()));
    if let Some(dir) = &local {
        let candidate = dir.join("config.json");
        if candidate.exists() {
            return candidate;
        }
        let probe = dir.join(".wdps-write-test");
        if fs::write(&probe, b"ok").is_ok() {
            let _ = fs::remove_file(&probe);
            return candidate;
        }
    }
    let mut dir = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    dir.push("WingerDash");
    let _ = fs::create_dir_all(&dir);
    dir.join("config.json")
}

pub fn load() -> Config {
    let path = config_path();
    if let Ok(text) = fs::read_to_string(&path) {
        if let Ok(cfg) = serde_json::from_str::<Config>(&text) {
            return cfg;
        }
    }
    Config::default()
}

pub fn save(cfg: &Config) {
    let path = config_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string_pretty(cfg) {
        let _ = fs::write(path, text);
    }
}

#[derive(Clone, Debug)]
pub struct DriveInfo {
    /// Name shown in the UI, e.g. "Диск C:"
    pub label: String,
    /// e.g. "C:\" or "/mnt/games"
    pub root: String,
    pub free: u64,
    pub total: u64,
}

/// Lists local fixed/removable drives ("C:\", "D:\", ...).
#[cfg(windows)]
pub fn list_drives() -> Vec<DriveInfo> {
    let mut drives = Vec::new();
    for c in b'C'..=b'Z' {
        let letter = c as char;
        let root = format!("{letter}:\\");
        if !Path::new(&root).exists() || !crate::win::is_local_disk(&root) {
            continue;
        }
        let (free, total) = crate::win::disk_space(Path::new(&root)).unwrap_or((0, 0));
        drives.push(DriveInfo {
            label: trf!("Диск {letter}:", "Drive {letter}:"),
            root,
            free,
            total,
        });
    }
    drives
}

/// Lists the home folder and every other mounted disk the user can write to.
#[cfg(not(windows))]
pub fn list_drives() -> Vec<DriveInfo> {
    let home = default_install_root();
    let _ = fs::create_dir_all(&home);
    let mounts = fs::read_to_string("/proc/self/mounts").unwrap_or_default();
    let mut roots = vec![(wdps_ui::tr!("Домашняя папка", "Home folder").to_owned(), home.clone())];
    roots.extend(
        extra_disks(&mounts, Path::new(&home))
            .into_iter()
            .filter(|root| is_writable(root))
            .map(|root| (shorten(&root), root)),
    );
    roots
        .into_iter()
        .map(|(label, root)| {
            let (free, total) = crate::win::disk_space(Path::new(&root)).unwrap_or((0, 0));
            DriveInfo {
                label,
                root,
                free,
                total,
            }
        })
        .collect()
}

/// Cuts the middle out of paths that are too long for a drive card.
#[cfg(not(windows))]
fn shorten(path: &str) -> String {
    let chars: Vec<char> = path.chars().collect();
    if chars.len() <= 34 {
        return path.to_owned();
    }
    let head: String = chars[..20].iter().collect();
    let tail: String = chars[chars.len() - 12..].iter().collect();
    format!("{head}…{tail}")
}

#[cfg(not(windows))]
fn is_writable(path: &str) -> bool {
    std::ffi::CString::new(path)
        .is_ok_and(|p| unsafe { libc::access(p.as_ptr(), libc::W_OK | libc::X_OK) == 0 })
}

/// Mount points of real disks other than the one holding `home`, one per device.
#[cfg(not(windows))]
fn extra_disks(mounts: &str, home: &Path) -> Vec<String> {
    let entries: Vec<(&str, String)> = mounts
        .lines()
        .filter_map(|line| {
            let mut fields = line.split(' ');
            let device = fields.next().filter(|d| d.starts_with("/dev/"))?;
            Some((device, unescape_mount(fields.next()?)))
        })
        .collect();
    let mut seen: Vec<&str> = entries
        .iter()
        .filter(|(_, root)| home.starts_with(root))
        .max_by_key(|(_, root)| root.len())
        .map(|(device, _)| *device)
        .into_iter()
        .collect();
    let mut out = Vec::new();
    for (device, root) in &entries {
        let system = ["/boot", "/efi", "/snap", "/var", "/usr", "/etc", "/nix"]
            .iter()
            .any(|p| Path::new(root).starts_with(p));
        if system || device.starts_with("/dev/loop") || seen.contains(device) {
            continue;
        }
        seen.push(device);
        out.push(root.clone());
    }
    out
}

/// Decodes the octal escapes (\040 for a space) used in /proc/mounts.
#[cfg(not(windows))]
fn unescape_mount(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let code = (bytes[i] == b'\\')
            .then(|| s.get(i + 1..i + 4))
            .flatten()
            .and_then(|o| u8::from_str_radix(o, 8).ok());
        if let Some(c) = code {
            out.push(c);
            i += 4;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Human readable byte size, e.g. "276,9 МБ" / "1,2 ГБ".
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    let text = if b >= GB {
        trf!("{:.2} ГБ", "{:.2} GB", b / GB)
    } else if b >= MB {
        trf!("{:.1} МБ", "{:.1} MB", b / MB)
    } else if b >= KB {
        trf!("{:.0} КБ", "{:.0} KB", b / KB)
    } else {
        trf!("{bytes} Б", "{bytes} B")
    };
    if wdps_ui::i18n::is_english() {
        text
    } else {
        text.replace('.', ",")
    }
}

/// Searches for the game executable inside `dir` (breadth-first, depth limited).
pub fn find_game_exe(dir: &Path) -> Option<PathBuf> {
    if !dir.exists() {
        return None;
    }
    let direct = dir.join(crate::consts::GAME_EXE_NAME);
    if direct.is_file() {
        return Some(direct);
    }
    let mut queue: std::collections::VecDeque<(PathBuf, usize)> =
        std::collections::VecDeque::new();
    queue.push_back((dir.to_path_buf(), 0));
    while let Some((current, depth)) = queue.pop_front() {
        if depth > 5 {
            continue;
        }
        let Ok(entries) = fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                queue.push_back((p, depth + 1));
            } else if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                if name.eq_ignore_ascii_case(crate::consts::GAME_EXE_NAME) {
                    return Some(p);
                }
            }
        }
    }
    None
}

/// Recursively copies `src` into `dst`, reporting copied bytes and honouring cancel.
/// Returns Err on any I/O failure; `cancelled` is set if the cancel flag fired.
pub fn copy_dir_recursive(
    src: &Path,
    dst: &Path,
    cancel: &std::sync::atomic::AtomicBool,
    progress: &mut dyn FnMut(u64),
) -> Result<bool, std::io::Error> {
    use std::sync::atomic::Ordering;
    fs::create_dir_all(dst)?;
    let mut entries: Vec<_> = fs::read_dir(src)?.flatten().collect();
    entries.sort_by_key(|e| e.path());
    for entry in entries {
        if cancel.load(Ordering::Relaxed) {
            return Ok(true);
        }
        let from = entry.path();
        let to = dst.join(entry.file_name());
        let meta = entry.metadata()?;
        if meta.is_dir() {
            if copy_dir_recursive(&from, &to, cancel, progress)? {
                return Ok(true);
            }
        } else {
            let mut reader = fs::File::open(&from)?;
            let mut writer = fs::File::create(&to)?;
            let mut buf = vec![0u8; 256 * 1024];
            loop {
                use std::io::{Read, Write};
                let n = reader.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                writer.write_all(&buf[..n])?;
                progress(n as u64);
            }
        }
    }
    Ok(false)
}

/// Total size in bytes of all files inside `dir`.
pub fn dir_size(dir: &Path) -> u64 {
    fn walk(dir: &Path, acc: &mut u64) {
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                if let Ok(meta) = entry.metadata() {
                    if meta.is_dir() {
                        walk(&entry.path(), acc);
                    } else {
                        *acc += meta.len();
                    }
                }
            }
        }
    }
    let mut acc = 0;
    walk(dir, &mut acc);
    acc
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    #[test]
    fn lists_each_extra_disk_once_and_skips_system_mounts() {
        let mounts = "\
proc /proc proc rw 0 0
/dev/sda2 / btrfs rw 0 0
/dev/sda2 /home btrfs rw 0 0
/dev/sda2 /var/tmp btrfs rw 0 0
/dev/sda1 /boot vfat rw 0 0
/dev/loop0 /snap/core squashfs ro 0 0
/dev/sdb1 /run/media/me/My\\040SSD ext4 rw 0 0
/dev/sdb1 /mnt/again ext4 rw 0 0
";
        assert_eq!(
            extra_disks(mounts, Path::new("/home/me/.local/share")),
            vec!["/run/media/me/My SSD".to_owned()]
        );
    }
}
