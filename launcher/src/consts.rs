// Shared constants and helpers for the Winger Dash launcher.

pub const APP_NAME: &str = "Winger Dash";
pub const LAUNCHER_VERSION: &str = env!("CARGO_PKG_VERSION");
/// Short version shown in the UI (e.g. "1.4").
pub const LAUNCHER_VERSION_SHORT: &str = "1.4";

/// Winger Dash dashboard account endpoints.
pub const ACCOUNT_LOGIN_URL: &str = "https://winger.ps.fhgdps.com/dashboard/login/login.php";
pub const ACCOUNT_PROFILE_URL: &str = "https://winger.ps.fhgdps.com/dashboard/profile/";

/// Public Google Drive page of the game archive (used as a fallback link).
pub const GAME_PAGE_URL: &str =
    "https://drive.google.com/file/d/1N-1G2tTZF7wUQYUYJTP9hybLNN_QsaTn/view?usp=sharing";
/// Direct download endpoint (no confirmation page) used by the downloader.
pub const GAME_DOWNLOAD_URL: &str =
    "https://drive.usercontent.google.com/download?id=1N-1G2tTZF7wUQYUYJTP9hybLNN_QsaTn&export=download&confirm=t";
pub const GAME_FILE_ID: &str = "1N-1G2tTZF7wUQYUYJTP9hybLNN_QsaTn";

/// Expected archive name on Google Drive, used to build a nice status line.
pub const GAME_ARCHIVE_NAME: &str = "Winger Dash-PC-2.2.zip";
pub const GAME_EXE_NAME: &str = "Winger Dash.exe";

pub const DISCORD_URL: &str = "https://dsc.gg/wdps";
pub const REPO_URL: &str = "https://github.com/WingerOpenSource/windows";
pub const RELEASES_URL: &str = "https://github.com/WingerOpenSource/windows/releases";
pub const RELEASES_API_URL: &str =
    "https://api.github.com/repos/WingerOpenSource/windows/releases?per_page=10";

/// Folder inside an install drive that holds the game files.
pub const INSTALL_DIR_NAME: &str = "Winger Dash";

/// Error identifiers shown to the user (kept exactly as specified by the product).
pub mod errors {
    use wdps_ui::tr;

    pub const INVALID_SERVER: &str = "IVALID_SERVER";
    pub const FAKE_DISC: &str = "FAKE_DISC";
    pub const DEL_ERR: &str = "DEL_ERR";
    pub const CONNECT_ERR: &str = "CONNECT_ERR";

    /// Human readable explanation for each code.
    pub fn describe(code: &str) -> &'static str {
        match code {
            INVALID_SERVER => tr!(
                "Не удалось связаться с сервером и установить игру",
                "Could not reach the server and install the game"
            ),
            FAKE_DISC => tr!(
                "Не удалось переместить файлы на диск",
                "Could not move the files to the drive"
            ),
            DEL_ERR => tr!("Не удалось удалить игру", "Could not delete the game"),
            CONNECT_ERR => tr!("Не удалось связаться с localhost", "Could not connect to localhost"),
            _ => tr!("Неизвестная ошибка", "Unknown error"),
        }
    }
}

/// Normalizes a user typed URL or opens it in the default browser.
pub fn open_url(url: &str) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}
