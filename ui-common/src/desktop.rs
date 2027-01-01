//! Linux desktop integration shared by the installer and the launcher's uninstaller.

use std::path::{Path, PathBuf};

use crate::APP_ID;

fn data_home() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/".into()))
                .join(".local/share")
        })
}

/// Application menu entry.
pub fn menu_entry() -> PathBuf {
    data_home().join(format!("applications/{APP_ID}.desktop"))
}

pub fn icon() -> PathBuf {
    data_home().join(format!("icons/{APP_ID}.png"))
}

/// Shortcut on the desktop; `None` when the user has no desktop folder.
pub fn desktop_entry() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let dir = std::process::Command::new("xdg-user-dir")
        .arg("DESKTOP")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| PathBuf::from(s.trim()))
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join("Desktop"));
    // xdg-user-dir answers with the home folder when there is no desktop.
    (dir != home && dir.is_dir()).then(|| dir.join(format!("{APP_ID}.desktop")))
}

/// Everything the installer creates outside of the launcher's folder.
pub fn installed_files() -> Vec<PathBuf> {
    [menu_entry(), icon()].into_iter().chain(desktop_entry()).collect()
}

/// Quotes a path for the Exec key of a desktop entry.
fn quote_exec(path: &Path) -> String {
    let mut out = String::from("\"");
    for c in path.to_string_lossy().chars() {
        match c {
            // Escaped once for the quoted argument and once more for the string value.
            '\\' => out.push_str("\\\\\\\\"),
            '"' | '`' | '$' => {
                out.push_str("\\\\");
                out.push(c);
            }
            '%' => out.push_str("%%"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn entry_contents(exe: &Path) -> String {
    let exec = quote_exec(exe);
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Winger Dash\n\
         Comment=Winger Dash Launcher\n\
         Exec={exec}\n\
         Icon={icon}\n\
         Terminal=false\n\
         Categories=Game;\n\
         StartupWMClass={APP_ID}\n\
         Actions=uninstall;\n\
         \n\
         [Desktop Action uninstall]\n\
         Name=Uninstall Winger Dash Launcher\n\
         Name[ru]=Удалить Winger Dash Launcher\n\
         Exec={exec} --uninstall\n",
        icon = icon().display(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_exec_paths() {
        assert_eq!(quote_exec(Path::new("/a b/100%")), "\"/a b/100%%\"");
        assert_eq!(quote_exec(Path::new("/a$b")), "\"/a\\\\$b\"");
    }
}
