//! Persistent launcher configuration stored next to the launcher executable
//! (or in %APPDATA%\WingerDash when the exe folder is read-only).

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use wdps_ui::i18n::Lang;

use crate::consts::INSTALL_DIR_NAME;
use wdps_ui::trf;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Config {
    /// Install drive root, e.g. "C:\".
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

impl Default for Config {
    fn default() -> Self {
        Self {
            install_drive: "C:\\".to_owned(),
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
    /// e.g. "C:\"
    pub root: String,
    pub free: u64,
    pub total: u64,
}

/// Lists local fixed/removable drives ("C:\", "D:\", ...).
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
