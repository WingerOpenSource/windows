//! Launcher payload embedded into the installer (replaced by the release workflow).

use std::io::Write;
use std::{fs, io, path::Path};

pub const LAUNCHER_EXE: &[u8] = include_bytes!("../payload/WingerDashLauncher.exe");

/// True when `bytes` start with the PE magic ("MZ").
pub fn is_valid_payload(bytes: &[u8]) -> bool {
    bytes.len() > 4096 && bytes.starts_with(b"MZ")
}

pub fn write_payload(path: &Path) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut f = fs::File::create(path)?;
    f.write_all(LAUNCHER_EXE)?;
    f.flush()
}
