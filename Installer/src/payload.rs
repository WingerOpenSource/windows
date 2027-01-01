//! Launcher payload embedded into the installer (replaced by the release workflow).

use std::io::Write;
use std::{fs, io, path::Path};

#[cfg(windows)]
pub const LAUNCHER_EXE: &[u8] = include_bytes!("../payload/WingerDashLauncher.exe");

#[cfg(not(windows))]
pub const LAUNCHER_EXE: &[u8] = include_bytes!("../payload/WingerDashLauncher");

/// True when `bytes` start with the magic of a native executable (PE or ELF).
pub fn is_valid_payload(bytes: &[u8]) -> bool {
    bytes.len() > 4096 && bytes.starts_with(if cfg!(windows) { &b"MZ"[..] } else { &b"\x7fELF"[..] })
}

pub fn write_payload(path: &Path) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    // A running launcher cannot be overwritten on Linux, but it can be unlinked.
    #[cfg(not(windows))]
    let _ = fs::remove_file(path);
    let mut f = fs::File::create(path)?;
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::PermissionsExt;
        f.set_permissions(fs::Permissions::from_mode(0o755))?;
    }
    f.write_all(LAUNCHER_EXE)?;
    f.flush()
}
