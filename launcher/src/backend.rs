//! Background workers: download from Google Drive, extraction, installation,
//! relocation (with re-download fallback), deletion, launching and updates.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::config::{self, Config, DriveInfo};
use crate::consts::*;
#[cfg(not(windows))]
use crate::proton;
use crate::win;
use wdps_ui::{tr, trf};

#[derive(Clone, Debug)]
pub struct AppError {
    pub code: String,
    pub desc: String,
    pub detail: String,
}

impl AppError {
    pub fn new(code: &str, detail: impl Into<String>) -> Self {
        Self {
            code: code.to_owned(),
            desc: errors::describe(code).to_owned(),
            detail: detail.into(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Error,
}

#[derive(Clone, Debug)]
pub struct Toast {
    pub text: String,
    pub kind: ToastKind,
    pub at: Instant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskKind {
    Download,
    Extract,
    Relocate,
    Delete,
}

#[derive(Clone, Debug)]
pub struct Task {
    pub kind: TaskKind,
    pub title: String,
    pub detail: String,
    pub fraction: Option<f32>,
    pub cancel: Arc<AtomicBool>,
}

#[derive(Clone, Debug)]
pub enum UpdateState {
    Idle,
    Checking,
    Latest(String),
    Newer { version: String, url: String },
    Failed,
}

#[derive(Clone, Debug)]
pub enum ResumeAction {
    ReinstallTo(String),
}

pub struct Shared {
    pub cfg: Config,
    pub drives: Vec<DriveInfo>,
    pub running_pids: Vec<u32>,
    pub task: Option<Task>,
    pub error: Option<AppError>,
    pub resume: Option<(ResumeAction, AppError)>,
    pub toast: Option<Toast>,
    pub update: UpdateState,
    pub installed: bool,
    pub raise: bool,
    pub watchdog_stop: Arc<AtomicBool>,
    /// The game cannot start without Proton: the UI offers to install it.
    #[cfg(not(windows))]
    pub proton_missing: bool,
    pub account: crate::account::AccountState,
    pub account_http: Option<reqwest::blocking::Client>,
    toast_seq: u64,
}

impl Shared {
    pub fn new() -> Self {
        Self {
            cfg: config::load(),
            drives: Vec::new(),
            running_pids: Vec::new(),
            task: None,
            error: None,
            resume: None,
            toast: None,
            update: UpdateState::Idle,
            installed: false,
            raise: false,
            watchdog_stop: Arc::new(AtomicBool::new(true)),
            #[cfg(not(windows))]
            proton_missing: false,
            account: crate::account::AccountState::LoggedOut,
            account_http: None,
            toast_seq: 0,
        }
    }

    pub fn show_toast(&mut self, text: impl Into<String>, kind: ToastKind) {
        self.toast_seq = self.toast_seq.wrapping_add(1);
        self.toast = Some(Toast {
            text: text.into(),
            kind,
            at: Instant::now(),
        });
    }
}

enum WorkerAbort {
    Cancelled,
    Failed(AppError),
}

fn fail(code: &str, detail: impl Into<String>) -> WorkerAbort {
    WorkerAbort::Failed(AppError::new(code, detail))
}

fn update_task(
    shared: &Arc<Mutex<Shared>>,
    ctx: &egui::Context,
    f: impl FnOnce(&mut Task),
) {
    {
        let mut s = shared.lock().unwrap();
        if let Some(t) = s.task.as_mut() {
            f(t);
        }
    }
    ctx.request_repaint();
}

/// Entry point: install the game to `drive` (e.g. "D:\").
pub fn start_install(shared: Arc<Mutex<Shared>>, ctx: egui::Context, drive: String, reinstall: bool) {
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut s = shared.lock().unwrap();
        if s.task.is_some() {
            return;
        }
        s.error = None;
        s.resume = None;
        s.cfg.install_drive = drive.clone();
        config::save(&s.cfg);
        s.task = Some(Task {
            kind: TaskKind::Download,
            title: if reinstall {
                tr!("Переустановка игры…", "Reinstalling the game…").into()
            } else {
                tr!("Загрузка игры…", "Downloading the game…").into()
            },
            detail: tr!("Подключение к серверу…", "Connecting to the server…").into(),
            fraction: None,
            cancel: cancel.clone(),
        });
    }
    ctx.request_repaint();

    std::thread::spawn(move || {
        install_worker(shared, ctx, drive, cancel, reinstall);
    });
}

fn set_error_and_finish(shared: &Arc<Mutex<Shared>>, ctx: &egui::Context, err: AppError, cleanup_dir: Option<&Path>) {
    if let Some(dir) = cleanup_dir {
        let _ = std::fs::remove_dir_all(dir);
    }
    {
        let mut s = shared.lock().unwrap();
        s.task = None;
        s.installed = s.cfg.is_installed();
        s.error = Some(err);
    }
    ctx.request_repaint();
}

fn install_worker(
    shared: Arc<Mutex<Shared>>,
    ctx: egui::Context,
    drive: String,
    cancel: Arc<AtomicBool>,
    reinstall: bool,
) {
    let dir = PathBuf::from(&drive).join(INSTALL_DIR_NAME);
    let zip_path = dir.join("game.zip");

    let outcome: Result<(), WorkerAbort> = (|| {
        if dir.exists() {
            std::fs::remove_dir_all(&dir).map_err(|e| {
                fail(
                    errors::FAKE_DISC,
                    trf!("Не удалось очистить папку {}: {e}", "Could not clear the folder {}: {e}", dir.display()),
                )
            })?;
        }
        std::fs::create_dir_all(&dir).map_err(|e| {
            fail(
                errors::FAKE_DISC,
                trf!("Не удалось создать папку {}: {e}", "Could not create the folder {}: {e}", dir.display()),
            )
        })?;
        download_archive(&ctx, &shared, &dir, &zip_path, &cancel)?;
        let exe = if is_rar_archive(&zip_path) {
            extract_rar_archive(&ctx, &shared, &zip_path, &dir, &cancel)?
        } else {
            extract_archive(&ctx, &shared, &zip_path, &dir, &cancel)?
        };
        let _ = std::fs::remove_file(&zip_path);
        let rel = exe
            .strip_prefix(&dir)
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|_| GAME_EXE_NAME.to_owned());
        let cfg = {
            let mut s = shared.lock().unwrap();
            s.cfg.install_drive = drive.clone();
            s.cfg.exe_rel = Some(rel);
            config::save(&s.cfg);
            s.cfg.clone()
        };
        if let Err(e) = launch_game(&cfg, &shared) {
            {
                let mut s = shared.lock().unwrap();
                #[cfg(not(windows))]
                if s.proton_missing {
                    return Ok(());
                }
                s.task = None;
                s.installed = s.cfg.is_installed();
                s.show_toast(trf!("Игра установлена, но не запустилась: {}", "The game was installed but did not start: {}", e.detail), ToastKind::Error);
            }
            ctx.request_repaint();
            return Ok(());
        }
        Ok(())
    })();

    match outcome {
        Ok(()) => {
            let mut s = shared.lock().unwrap();
            s.task = None;
            s.installed = s.cfg.is_installed();
            #[cfg(not(windows))]
            let needs_proton = s.proton_missing;
            #[cfg(windows)]
            let needs_proton = false;
            let text = if needs_proton {
                tr!("Игра установлена, но нужен Proton", "The game is installed but needs Proton").to_owned()
            } else if reinstall {
                trf!("Игра переустановлена на диск {drive}", "The game was reinstalled to {drive}")
            } else {
                tr!("Игра установлена и запущена", "The game is installed and running").to_owned()
            };
            s.show_toast(text, ToastKind::Success);
        }
        Err(WorkerAbort::Cancelled) => {
            let _ = std::fs::remove_dir_all(&dir);
            let mut s = shared.lock().unwrap();
            s.task = None;
            s.installed = s.cfg.is_installed();
            s.show_toast(tr!("Загрузка остановлена", "Download stopped"), ToastKind::Info);
        }
        Err(WorkerAbort::Failed(e)) => {
            set_error_and_finish(&shared, &ctx, e, Some(&dir));
        }
    }
    ctx.request_repaint();
}

fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn build_client() -> Result<reqwest::blocking::Client, WorkerAbort> {
    reqwest::blocking::Client::builder()
        .user_agent(format!("WingerDashLauncher/{LAUNCHER_VERSION}"))
        .connect_timeout(Duration::from_secs(25))
        .redirect(reqwest::redirect::Policy::limited(10))
        .build()
        .map_err(|e| fail(errors::INVALID_SERVER, trf!("HTTP клиент: {e}", "HTTP client: {e}")))
}

fn download_archive(
    ctx: &egui::Context,
    shared: &Arc<Mutex<Shared>>,
    dest_dir: &Path,
    dest: &Path,
    cancel: &AtomicBool,
) -> Result<(), WorkerAbort> {
    let client = build_client()?;
    let mut resp = client
        .get(GAME_DOWNLOAD_URL)
        .send()
        .map_err(|e| fail(errors::INVALID_SERVER, trf!("Нет связи с сервером: {e}", "Cannot reach the server: {e}")))?;
    if !resp.status().is_success() {
        return Err(fail(
            errors::INVALID_SERVER,
            trf!("Сервер ответил кодом {}", "The server responded with code {}", resp.status().as_u16()),
        ));
    }

    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    if content_type.contains("text/html") {
        // Google Drive confirmation page: extract the tokens and retry once.
        let body = resp.text().unwrap_or_default();
        let confirm = extract_input_value(&body, "confirm").unwrap_or_default();
        let uuid = extract_input_value(&body, "uuid").unwrap_or_default();
        if confirm.is_empty() {
            return Err(fail(
                errors::INVALID_SERVER,
                tr!(
                    "Google Drive вернул страницу вместо архива игры",
                    "Google Drive returned a page instead of the game archive"
                ),
            ));
        }
        let mut url = format!(
            "{GAME_DOWNLOAD_URL}&confirm={}",
            url_encode(&confirm)
        );
        if !uuid.is_empty() {
            url.push_str(&format!("&uuid={}", url_encode(&uuid)));
        }
        resp = client
            .get(&url)
            .send()
            .map_err(|e| fail(errors::INVALID_SERVER, trf!("Нет связи с сервером: {e}", "Cannot reach the server: {e}")))?;
        if !resp.status().is_success() {
            return Err(fail(
                errors::INVALID_SERVER,
                trf!("Сервер ответил кодом {}", "The server responded with code {}", resp.status().as_u16()),
            ));
        }
    }

    let total = resp.content_length().unwrap_or(0);
    if total > 0 {
        if let Some((free, _)) = win::disk_space(dest_dir) {
            let needed = total.saturating_mul(2).saturating_add(64 * 1024 * 1024);
            if free < needed {
                return Err(fail(
                    errors::FAKE_DISC,
                    trf!(
                        "Недостаточно места на диске: нужно {}, свободно {}",
                        "Not enough disk space: {} needed, {} free",
                        config::format_bytes(needed),
                        config::format_bytes(free)
                    ),
                ));
            }
        }
    }

    let mut file = std::fs::File::create(dest).map_err(|e| {
        fail(
            errors::FAKE_DISC,
            trf!("Не удалось создать файл {}: {e}", "Could not create the file {}: {e}", dest.display()),
        )
    })?;
    let mut buf = vec![0u8; 128 * 1024];
    let mut done: u64 = 0;
    let started = Instant::now();
    let mut last_ui = Instant::now();

    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(WorkerAbort::Cancelled);
        }
        match resp.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                file.write_all(&buf[..n]).map_err(|e| {
                    fail(
                        errors::FAKE_DISC,
                        trf!("Ошибка записи на диск: {e}", "Disk write error: {e}"),
                    )
                })?;
                done += n as u64;
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => {
                return Err(fail(
                    errors::INVALID_SERVER,
                    trf!("Загрузка прервалась: {e}", "The download was interrupted: {e}"),
                ))
            }
        }
        if last_ui.elapsed() >= Duration::from_millis(90) {
            let frac = if total > 0 {
                Some((done as f32 / total as f32).clamp(0.0, 1.0))
            } else {
                None
            };
            let speed = done as f64 / started.elapsed().as_secs_f64().max(0.001);
            let detail = if total > 0 {
                trf!(
                    "{} из {} · {}/с", "{} of {} · {}/s",
                    config::format_bytes(done),
                    config::format_bytes(total),
                    config::format_bytes(speed as u64)
                )
            } else {
                trf!(
                    "{} · {}/с", "{} · {}/s",
                    config::format_bytes(done),
                    config::format_bytes(speed as u64)
                )
            };
            update_task(shared, ctx, |t| {
                t.kind = TaskKind::Download;
                t.detail = detail;
                t.fraction = frac;
            });
            last_ui = Instant::now();
        }
    }
    let _ = file.flush();
    drop(file);

    if total > 0 && done < total {
        return Err(fail(
            errors::INVALID_SERVER,
            trf!(
                "Загрузка прервалась: получено {} из {}",
                "The download was interrupted: received {} of {}",
                config::format_bytes(done),
                config::format_bytes(total)
            ),
        ));
    }
    // Verify the archive signature: ZIP ("PK\x03\x04") or RAR ("Rar!").
    let mut head = [0u8; 8];
    let n = std::fs::File::open(dest)
        .and_then(|mut f| f.read(&mut head))
        .unwrap_or(0);
    let ok = n >= 4 && (&head[..4] == b"PK\x03\x04" || &head[..4] == b"Rar!");
    if !ok {
        return Err(fail(
            errors::INVALID_SERVER,
            tr!(
                "Сервер вернул не архив игры (повреждённый ответ)",
                "The server did not return a game archive (corrupted response)"
            ),
        ));
    }
    Ok(())
}

fn is_rar_archive(path: &Path) -> bool {
    let mut head = [0u8; 4];
    std::fs::File::open(path)
        .and_then(|mut f| f.read(&mut head))
        .map(|n| n >= 4 && &head == b"Rar!")
        .unwrap_or(false)
}

/// Extracts an RAR5 archive (the game upload may be a RAR even with a .zip name).
fn extract_rar_archive(
    ctx: &egui::Context,
    shared: &Arc<Mutex<Shared>>,
    archive_path: &Path,
    dir: &Path,
    cancel: &AtomicBool,
) -> Result<PathBuf, WorkerAbort> {
    let archive = rar::ArchiveReader::open(archive_path, "").map_err(|e| {
        fail(
            errors::INVALID_SERVER,
            trf!("Не удалось открыть архив игры: {e}", "Could not open the game archive: {e}"),
        )
    })?;
    let entries = archive.entries();
    let count = entries.len();
    let total_bytes: u64 = entries.iter().map(|e| e.size()).sum::<u64>().max(1);
    let mut done: u64 = 0;
    let mut last_ui = Instant::now();
    let mut buf = vec![0u8; 256 * 1024];

    for (i, entry) in entries.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(WorkerAbort::Cancelled);
        }
        let rel_path = Path::new(entry.name());
        // Reject absolute paths and parent-directory traversal.
        let unsafe_path = rel_path.is_absolute()
            || rel_path.components().any(|c| {
                matches!(
                    c,
                    std::path::Component::ParentDir
                        | std::path::Component::RootDir
                        | std::path::Component::Prefix(_)
                )
            });
        if unsafe_path {
            continue;
        }
        let out = dir.join(rel_path);
        if entry.is_dir() {
            std::fs::create_dir_all(&out).map_err(|e| {
                fail(
                    errors::FAKE_DISC,
                    trf!("Не удалось создать папку {}: {e}", "Could not create the folder {}: {e}", out.display()),
                )
            })?;
        } else {
            if let Some(parent) = out.parent() {
                std::fs::create_dir_all(parent).map_err(|e| {
                    fail(
                        errors::FAKE_DISC,
                        trf!("Не удалось создать папку {}: {e}", "Could not create the folder {}: {e}", parent.display()),
                    )
                })?;
            }
            let mut reader = archive.reader(i).map_err(|e| {
                fail(
                    errors::INVALID_SERVER,
                    trf!("Ошибка чтения архива: {e}", "Archive read error: {e}"),
                )
            })?;
            let mut f = std::fs::File::create(&out).map_err(|e| {
                fail(
                    errors::FAKE_DISC,
                    trf!("Не удалось записать {}: {e}", "Could not write {}: {e}", out.display()),
                )
            })?;
            loop {
                if cancel.load(Ordering::Relaxed) {
                    return Err(WorkerAbort::Cancelled);
                }
                let n = reader.read(&mut buf).map_err(|e| {
                    fail(
                        errors::INVALID_SERVER,
                        trf!("Ошибка распаковки {}: {e}", "Could not unpack {}: {e}", out.display()),
                    )
                })?;
                if n == 0 {
                    break;
                }
                f.write_all(&buf[..n]).map_err(|e| {
                    fail(
                        errors::FAKE_DISC,
                        trf!("Ошибка записи {}: {e}", "Write error {}: {e}", out.display()),
                    )
                })?;
                done += n as u64;
                if last_ui.elapsed() >= Duration::from_millis(90) {
                    let frac = ((done as f64 / total_bytes as f64).clamp(0.0, 1.0)) as f32;
                    update_task(shared, ctx, |t| {
                        t.kind = TaskKind::Extract;
                        t.title = tr!("Распаковка игры…", "Unpacking the game…").into();
                        t.detail = trf!("Файл {} из {}", "File {} of {}", i + 1, count);
                        t.fraction = Some(frac);
                    });
                    last_ui = Instant::now();
                }
            }
        }
        if last_ui.elapsed() >= Duration::from_millis(90) || i + 1 == count {
            let frac = ((done as f64 / total_bytes as f64).clamp(0.0, 1.0)) as f32;
            update_task(shared, ctx, |t| {
                t.kind = TaskKind::Extract;
                t.title = tr!("Распаковка игры…", "Unpacking the game…").into();
                t.detail = trf!("Файл {} из {}", "File {} of {}", i + 1, count);
                t.fraction = Some(frac);
            });
            last_ui = Instant::now();
        }
    }
    config::find_game_exe(dir).ok_or_else(|| {
        fail(
            errors::INVALID_SERVER,
            tr!(
                "В архиве игры не найден Winger Dash.exe",
                "Winger Dash.exe was not found in the game archive"
            ),
        )
    })
}

/// Finds `value="..."` of `<input name="NAME" ...>` in Google's confirmation HTML.
fn extract_input_value(html: &str, name: &str) -> Option<String> {
    let needle = format!("name=\"{name}\"");
    let pos = html.find(&needle)?;
    // value may be before or after the name attribute; search the whole tag.
    let tag_start = html[..pos].rfind('<').unwrap_or(0);
    let tag_end = html[pos..].find('>').map(|i| pos + i).unwrap_or(html.len());
    let tag = &html[tag_start..tag_end];
    let vpos = tag.find("value=\"")? + "value=\"".len();
    let rest = &tag[vpos..];
    let end = rest.find('"')?;
    Some(rest[..end].to_owned())
}

fn extract_archive(
    ctx: &egui::Context,
    shared: &Arc<Mutex<Shared>>,
    zip_path: &Path,
    dir: &Path,
    cancel: &AtomicBool,
) -> Result<PathBuf, WorkerAbort> {
    let file = std::fs::File::open(zip_path).map_err(|e| {
        fail(
            errors::INVALID_SERVER,
            trf!("Не удалось открыть архив: {e}", "Could not open the archive: {e}"),
        )
    })?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| {
        fail(
            errors::INVALID_SERVER,
            trf!("Архив игры повреждён: {e}", "The game archive is corrupted: {e}"),
        )
    })?;
    let count = archive.len();
    let mut last_ui = Instant::now();
    for i in 0..count {
        if cancel.load(Ordering::Relaxed) {
            return Err(WorkerAbort::Cancelled);
        }
        let mut entry = archive.by_index(i).map_err(|e| {
            fail(
                errors::INVALID_SERVER,
                trf!("Ошибка чтения архива: {e}", "Archive read error: {e}"),
            )
        })?;
        let Some(rel) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        let out = dir.join(&rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&out).map_err(|e| {
                fail(
                    errors::FAKE_DISC,
                    trf!("Не удалось создать папку {}: {e}", "Could not create the folder {}: {e}", out.display()),
                )
            })?;
        } else {
            if let Some(parent) = out.parent() {
                std::fs::create_dir_all(parent).map_err(|e| {
                    fail(
                        errors::FAKE_DISC,
                        trf!("Не удалось создать папку {}: {e}", "Could not create the folder {}: {e}", parent.display()),
                    )
                })?;
            }
            let mut f = std::fs::File::create(&out).map_err(|e| {
                fail(
                    errors::FAKE_DISC,
                    trf!("Не удалось записать {}: {e}", "Could not write {}: {e}", out.display()),
                )
            })?;
            std::io::copy(&mut entry, &mut f).map_err(|e| {
                fail(
                    errors::FAKE_DISC,
                    trf!("Ошибка распаковки {}: {e}", "Could not unpack {}: {e}", out.display()),
                )
            })?;
        }
        if last_ui.elapsed() >= Duration::from_millis(90) || i + 1 == count {
            let frac = ((i + 1) as f32 / count.max(1) as f32).clamp(0.0, 1.0);
            update_task(shared, ctx, |t| {
                t.kind = TaskKind::Extract;
                t.title = tr!("Распаковка игры…", "Unpacking the game…").into();
                t.detail = trf!("Файл {} из {}", "File {} of {}", i + 1, count);
                t.fraction = Some(frac);
            });
            last_ui = Instant::now();
        }
    }
    drop(archive);
    config::find_game_exe(dir).ok_or_else(|| {
        fail(
            errors::INVALID_SERVER,
            tr!(
                "В архиве игры не найден Winger Dash.exe",
                "Winger Dash.exe was not found in the game archive"
            ),
        )
    })
}

fn launch_error(detail: impl Into<String>) -> AppError {
    AppError {
        code: "LAUNCH_ERR".to_owned(),
        desc: tr!("Не удалось запустить игру", "Could not start the game").to_owned(),
        detail: detail.into(),
    }
}

/// Reaps the Proton wrapper and reports a start that failed right away.
#[cfg(not(windows))]
fn watch_proton(mut child: std::process::Child, stop: Arc<AtomicBool>, shared: Arc<Mutex<Shared>>) {
    win::set_launched(Some(child.id()));
    let started = Instant::now();
    std::thread::spawn(move || {
        let status = child.wait();
        win::set_launched(None);
        // `stop` is already set when the user closed the game from the launcher.
        let stopped = stop.swap(true, Ordering::Relaxed);
        if let Ok(status) = status {
            if !stopped && !status.success() && started.elapsed() < Duration::from_secs(30) {
                shared.lock().unwrap().error = Some(launch_error(trf!(
                    "Proton завершился с ошибкой ({status}). Журнал: {}",
                    "Proton exited with an error ({status}). Log: {}",
                    proton::log_path().display()
                )));
            }
        }
    });
}

/// Downloads GE-Proton and then starts the game the user wanted to play.
#[cfg(not(windows))]
pub fn start_proton_install(shared: Arc<Mutex<Shared>>, ctx: egui::Context) {
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut s = shared.lock().unwrap();
        if s.task.is_some() {
            return;
        }
        s.error = None;
        s.task = Some(Task {
            kind: TaskKind::Download,
            title: tr!("Загрузка Proton…", "Downloading Proton…").into(),
            detail: tr!("Подключение к GitHub…", "Connecting to GitHub…").into(),
            fraction: None,
            cancel: cancel.clone(),
        });
    }
    ctx.request_repaint();

    std::thread::spawn(move || {
        let result = match build_client() {
            Ok(client) => {
                let mut last_ui = Instant::now();
                proton::install_latest(&client, &cancel, &mut |p| {
                    if last_ui.elapsed() < Duration::from_millis(90) {
                        return;
                    }
                    last_ui = Instant::now();
                    let (kind, title, done, total) = match p {
                        proton::Progress::Download { done, total } => {
                            (TaskKind::Download, tr!("Загрузка Proton…", "Downloading Proton…"), done, total)
                        }
                        proton::Progress::Extract { done, total } => {
                            (TaskKind::Extract, tr!("Распаковка Proton…", "Unpacking Proton…"), done, total)
                        }
                    };
                    update_task(&shared, &ctx, |t| {
                        t.kind = kind;
                        t.title = title.into();
                        t.detail = trf!(
                            "{} из {}", "{} of {}",
                            config::format_bytes(done),
                            config::format_bytes(total)
                        );
                        t.fraction = Some((done as f32 / total.max(1) as f32).clamp(0.0, 1.0));
                    });
                })
            }
            Err(WorkerAbort::Failed(e)) => Err(proton::InstallError::Network(e.detail)),
            Err(WorkerAbort::Cancelled) => Err(proton::InstallError::Cancelled),
        };
        let proton_error = |detail| AppError {
            code: "PROTON_ERR".to_owned(),
            desc: tr!("Не удалось установить Proton", "Could not install Proton").to_owned(),
            detail,
        };
        {
            let mut s = shared.lock().unwrap();
            s.task = None;
            match &result {
                Ok(()) => {}
                Err(proton::InstallError::Cancelled) => {
                    s.show_toast(tr!(
                        "Установка Proton отменена",
                        "Proton installation cancelled"
                    ), ToastKind::Info);
                }
                Err(proton::InstallError::Network(e) | proton::InstallError::Disk(e)) => {
                    s.error = Some(proton_error(e.clone()));
                }
            }
        }
        ctx.request_repaint();
        if result.is_ok() {
            start_launch(shared, ctx);
        }
    });
}

/// Launches the game executable with configured flags and starts the window watchdog.
pub fn launch_game(cfg: &Config, shared: &Arc<Mutex<Shared>>) -> Result<(), AppError> {
    let exe = cfg.game_exe();
    if !exe.is_file() {
        return Err(AppError::new(
            errors::DEL_ERR,
            tr!(
                "Файл игры не найден. Переустановите игру.",
                "The game file was not found. Please reinstall the game."
            ),
        ));
    }
    let args = cfg.launch_args();
    #[cfg(windows)]
    let mut cmd = std::process::Command::new(&exe);
    #[cfg(not(windows))]
    let mut cmd = {
        let Some(proton) = proton::find() else {
            shared.lock().unwrap().proton_missing = true;
            return Err(launch_error(tr!("Proton не найден", "Proton not found")));
        };
        proton::command(&proton, &exe).map_err(|e| launch_error(e.to_string()))?
    };
    cmd.args(&args);
    if let Some(parent) = exe.parent() {
        cmd.current_dir(parent);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0);
    }
    let child = cmd.spawn().map_err(|e| launch_error(e.to_string()))?;
    let pid = child.id();
    let stop = Arc::new(AtomicBool::new(false));
    #[cfg(not(windows))]
    watch_proton(child, stop.clone(), shared.clone());
    {
        let mut s = shared.lock().unwrap();
        s.watchdog_stop = stop.clone();
        s.running_pids = vec![pid];
    }
    let pids = vec![pid];
    let noboarder = cfg.flag_noboarder;
    let fixwindow = cfg.flag_fixwindow;
    std::thread::spawn(move || {
        win::run_window_watchdog(pids, noboarder, fixwindow, stop);
    });
    Ok(())
}

/// Starts the game from the UI "Играть" button.
pub fn start_launch(shared: Arc<Mutex<Shared>>, ctx: egui::Context) {
    let cfg = {
        let mut s = shared.lock().unwrap();
        if s.task.is_some() || !s.cfg.is_installed() || !s.running_pids.is_empty() {
            return;
        }
        s.error = None;
        s.cfg.clone()
    };
    match launch_game(&cfg, &shared) {
        Ok(()) => {
            let mut s = shared.lock().unwrap();
            s.show_toast(tr!("Игра запущена", "The game is running"), ToastKind::Success);
        }
        Err(e) => {
            let mut s = shared.lock().unwrap();
            #[cfg(not(windows))]
            let e = if s.proton_missing { None } else { Some(e) };
            #[cfg(windows)]
            let e = Some(e);
            s.error = e;
        }
    }
    ctx.request_repaint();
}

/// Red "Остановить" button: closes the running game.
pub fn stop_game(shared: Arc<Mutex<Shared>>, ctx: egui::Context) {
    {
        let s = shared.lock().unwrap();
        s.watchdog_stop.store(true, Ordering::Relaxed);
        for pid in s.running_pids.clone() {
            win::kill_pid_tree(pid);
        }
    }
    win::kill_all_game_processes();
    {
        let mut s = shared.lock().unwrap();
        s.running_pids.clear();
        s.show_toast(tr!("Игра остановлена", "The game was stopped"), ToastKind::Info);
    }
    ctx.request_repaint();
}

/// Yellow "Остановить" button: cancels the running download / extraction / relocation.
pub fn cancel_task(shared: Arc<Mutex<Shared>>, ctx: egui::Context) {
    {
        let s = shared.lock().unwrap();
        if let Some(t) = &s.task {
            t.cancel.store(true, Ordering::Relaxed);
        }
    }
    ctx.request_repaint();
}

/// Deletes the game from disk (settings -> "Удалить игру").
pub fn start_delete(shared: Arc<Mutex<Shared>>, ctx: egui::Context) {
    let dir = {
        let mut s = shared.lock().unwrap();
        if s.task.is_some() {
            return;
        }
        s.error = None;
        s.resume = None;
        s.watchdog_stop.store(true, Ordering::Relaxed);
        let dir = s.cfg.install_dir();
        s.task = Some(Task {
            kind: TaskKind::Delete,
            title: tr!("Удаление игры…", "Deleting the game…").into(),
            detail: trf!("Удаляем {}", "Deleting {}", dir.display()),
            fraction: None,
            cancel: Arc::new(AtomicBool::new(false)),
        });
        dir
    };
    win::kill_all_game_processes();
    ctx.request_repaint();

    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(350));
        let res = if dir.exists() {
            std::fs::remove_dir_all(&dir)
        } else {
            Ok(())
        };
        let mut s = shared.lock().unwrap();
        s.task = None;
        s.running_pids.clear();
        match res {
            Ok(()) => {
                s.cfg.exe_rel = None;
                config::save(&s.cfg);
                s.installed = false;
                s.show_toast(tr!("Игра удалена", "The game was deleted"), ToastKind::Success);
            }
            Err(e) => {
                s.installed = s.cfg.is_installed();
                s.error = Some(AppError::new(
                    errors::DEL_ERR,
                    trf!("Не удалось удалить {}: {e}", "Could not delete {}: {e}", dir.display()),
                ));
            }
        }
        drop(s);
        ctx.request_repaint();
    });
}

enum MoveOutcome {
    Moved,
    Cancelled,
    Failed(String),
}

/// Moves the installed game to another drive; falls back to re-download on failure.
pub fn start_relocate(shared: Arc<Mutex<Shared>>, ctx: egui::Context, new_drive: String) {
    let (old_dir, new_dir, old_drive, cancel) = {
        let mut s = shared.lock().unwrap();
        if s.task.is_some() {
            return;
        }
        if !s.cfg.is_installed() {
            s.cfg.install_drive = new_drive.clone();
            config::save(&s.cfg);
            s.show_toast(trf!("Диск установки: {new_drive}", "Install drive: {new_drive}"), ToastKind::Info);
            drop(s);
            ctx.request_repaint();
            return;
        }
        if config::same_root(&s.cfg.install_drive, &new_drive) {
            s.show_toast(tr!(
                "Игра уже установлена на этом диске",
                "The game is already installed on this drive"
            ), ToastKind::Info);
            drop(s);
            ctx.request_repaint();
            return;
        }
        if !s.running_pids.is_empty() {
            s.show_toast(tr!("Сначала закройте игру", "Close the game first"), ToastKind::Error);
            drop(s);
            ctx.request_repaint();
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        s.error = None;
        s.resume = None;
        s.task = Some(Task {
            kind: TaskKind::Relocate,
            title: tr!("Перемещение игры…", "Moving the game…").into(),
            detail: format!("{} → {}", s.cfg.install_drive, new_drive),
            fraction: Some(0.0),
            cancel: cancel.clone(),
        });
        (
            s.cfg.install_dir(),
            PathBuf::from(&new_drive).join(INSTALL_DIR_NAME),
            s.cfg.install_drive.clone(),
            cancel,
        )
    };
    ctx.request_repaint();

    std::thread::spawn(move || {
        let total = config::dir_size(&old_dir);
        let needed = total.saturating_add(64 * 1024 * 1024);
        let space_err = match win::disk_space(&new_dir) {
            Some((free, _)) if free < needed => Some(trf!(
                "На диске {new_drive} недостаточно места: нужно {}, свободно {}",
                "Not enough space on {new_drive}: {} needed, {} free",
                config::format_bytes(needed),
                config::format_bytes(free)
            )),
            _ => None,
        };

        let outcome = if let Some(err) = space_err {
            MoveOutcome::Failed(err)
        } else {
            let _ = std::fs::remove_dir_all(&new_dir);
            let mut copied: u64 = 0;
            let mut last = Instant::now();
            let res = config::copy_dir_recursive(&old_dir, &new_dir, &cancel, &mut |n| {
                copied += n;
                if total > 0 && (last.elapsed() >= Duration::from_millis(90) || copied >= total) {
                    let frac = (copied as f32 / total as f32).clamp(0.0, 1.0);
                    let done = copied;
                    update_task(&shared, &ctx, |t| {
                        t.kind = TaskKind::Relocate;
                        t.title = tr!("Перемещение игры…", "Moving the game…").into();
                        t.detail = trf!(
                            "{} из {}", "{} of {}",
                            config::format_bytes(done),
                            config::format_bytes(total)
                        );
                        t.fraction = Some(frac);
                    });
                    last = Instant::now();
                }
            });
            match res {
                Ok(true) => MoveOutcome::Cancelled,
                Ok(false) => {
                    if config::find_game_exe(&new_dir).is_some() {
                        MoveOutcome::Moved
                    } else {
                        let _ = std::fs::remove_dir_all(&new_dir);
                        MoveOutcome::Failed(tr!(
                            "Файлы игры не найдены на новом диске",
                            "The game files were not found on the new drive"
                        ).to_owned())
                    }
                }
                Err(e) => {
                    let _ = std::fs::remove_dir_all(&new_dir);
                    MoveOutcome::Failed(trf!("Ошибка копирования: {e}", "Copy error: {e}"))
                }
            }
        };

        match outcome {
            MoveOutcome::Cancelled => {
                let _ = std::fs::remove_dir_all(&new_dir);
                let mut s = shared.lock().unwrap();
                s.task = None;
                s.show_toast(tr!("Перемещение отменено", "Move cancelled"), ToastKind::Info);
            }
            MoveOutcome::Moved => {
                let del = std::fs::remove_dir_all(&old_dir);
                let mut s = shared.lock().unwrap();
                s.task = None;
                s.cfg.install_drive = new_drive.clone();
                config::save(&s.cfg);
                s.installed = s.cfg.is_installed();
                match del {
                    Ok(()) => s.show_toast(trf!("Игра перемещена на диск {new_drive}", "The game was moved to {new_drive}"), ToastKind::Success),
                    Err(e) => {
                        s.error = Some(AppError::new(
                            errors::DEL_ERR,
                            trf!(
                                "Игра перенесена на {new_drive}, но старую копию в {} удалить не удалось: {e}",
                                "The game was moved to {new_drive}, but the old copy in {} could not be deleted: {e}",
                                old_dir.display()
                            ),
                        ));
                    }
                }
            }
            MoveOutcome::Failed(reason) => {
                let _ = std::fs::remove_dir_all(&new_dir);
                let err = AppError::new(
                    errors::FAKE_DISC,
                    trf!(
                        "{reason}. Игра будет удалена с диска {old_drive} и загружена заново на диск {new_drive}.",
                        "{reason}. The game will be deleted from {old_drive} and downloaded again to {new_drive}."
                    ),
                );
                let mut s = shared.lock().unwrap();
                s.task = None;
                s.error = Some(err.clone());
                s.resume = Some((ResumeAction::ReinstallTo(new_drive.clone()), err));
            }
        }
        drop(shared);
        ctx.request_repaint();
    });
}

/// Continues after the user closes the FAKE_DISC dialog: delete old copy and re-download.
pub fn run_resume(shared: Arc<Mutex<Shared>>, ctx: egui::Context, action: ResumeAction) {
    match action {
        ResumeAction::ReinstallTo(new_drive) => {
            let old_dir = { shared.lock().unwrap().cfg.install_dir() };
            let cancel = Arc::new(AtomicBool::new(false));
            {
                let mut s = shared.lock().unwrap();
                if s.task.is_some() {
                    return;
                }
                s.error = None;
                s.task = Some(Task {
                    kind: TaskKind::Relocate,
                    title: tr!("Переустановка игры…", "Reinstalling the game…").into(),
                    detail: trf!("Удаляем старую копию в {}", "Deleting the old copy in {}", old_dir.display()),
                    fraction: None,
                    cancel: cancel.clone(),
                });
            }
            ctx.request_repaint();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(300));
                let del = if old_dir.exists() {
                    std::fs::remove_dir_all(&old_dir)
                } else {
                    Ok(())
                };
                if let Err(e) = del {
                    let mut s = shared.lock().unwrap();
                    s.task = None;
                    s.installed = s.cfg.is_installed();
                    s.error = Some(AppError::new(
                        errors::DEL_ERR,
                        trf!("Не удалось удалить старую копию {}: {e}", "Could not delete the old copy {}: {e}", old_dir.display()),
                    ));
                    drop(s);
                    ctx.request_repaint();
                    return;
                }
                {
                    let mut s = shared.lock().unwrap();
                    s.task = None;
                    s.installed = s.cfg.is_installed();
                }
                start_install(shared, ctx, new_drive, true);
            });
        }
    }
}

/// Periodically refreshes the list of running game PIDs and the installed flag.
pub fn start_monitor(shared: Arc<Mutex<Shared>>, ctx: egui::Context) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(700));
        let pids = win::find_pids_by_name(GAME_EXE_NAME);
        let changed = {
            let mut s = shared.lock().unwrap();
            let changed = s.running_pids != pids;
            s.running_pids = pids;
            let installed = s.cfg.is_installed();
            if s.installed != installed && s.task.is_none() {
                s.installed = installed;
            }
            changed
        };
        if changed {
            ctx.request_repaint();
        }
    });
}

/// Accepts "show" requests from a second launcher instance (localhost IPC).
pub fn start_instance_server(listener: std::net::TcpListener, shared: Arc<Mutex<Shared>>, ctx: egui::Context) {
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut buf = [0u8; 8];
            let n = stream.read(&mut buf).unwrap_or(0);
            if buf[..n].starts_with(b"show") {
                shared.lock().unwrap().raise = true;
                ctx.request_repaint();
            }
        }
    });
}

/// Tells the already running launcher instance to show its window.
pub fn notify_existing_instance() -> bool {
    use std::io::Write as _;
    match std::net::TcpStream::connect_timeout(
        &std::net::SocketAddr::from(([127, 0, 0, 1], 47811)),
        Duration::from_millis(800),
    ) {
        Ok(mut stream) => stream.write_all(b"show").is_ok(),
        Err(_) => false,
    }
}

/// Checks GitHub Releases for a newer launcher version.
pub fn check_updates(shared: Arc<Mutex<Shared>>, ctx: egui::Context) {
    {
        let mut s = shared.lock().unwrap();
        if matches!(s.update, UpdateState::Checking) {
            return;
        }
        s.update = UpdateState::Checking;
    }
    ctx.request_repaint();
    std::thread::spawn(move || {
        let state = fetch_latest_release();
        {
            let mut s = shared.lock().unwrap();
            s.update = state;
        }
        ctx.request_repaint();
    });
}

fn fetch_latest_release() -> UpdateState {
    let client = match reqwest::blocking::Client::builder()
        .user_agent(format!("WingerDashLauncher/{LAUNCHER_VERSION}"))
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(25))
        .build()
    {
        Ok(c) => c,
        Err(_) => return UpdateState::Failed,
    };
    let resp = match client
        .get(RELEASES_API_URL)
        .header("Accept", "application/vnd.github+json")
        .send()
    {
        Ok(r) => r,
        Err(_) => return UpdateState::Failed,
    };
    if !resp.status().is_success() {
        return UpdateState::Failed;
    }
    let text = match resp.text() {
        Ok(t) => t,
        Err(_) => return UpdateState::Failed,
    };
    let json: serde_json::Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(_) => return UpdateState::Failed,
    };
    let Some(arr) = json.as_array() else {
        return UpdateState::Failed;
    };
    let rel = arr
        .iter()
        .find(|r| {
            r.get("draft").and_then(|v| v.as_bool()) != Some(true)
                && r.get("prerelease").and_then(|v| v.as_bool()) != Some(true)
        })
        .or_else(|| arr.first());
    let Some(rel) = rel else {
        return UpdateState::Latest(LAUNCHER_VERSION.to_owned());
    };
    let tag = rel
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .trim_start_matches('v')
        .to_owned();
    let url = rel
        .get("html_url")
        .and_then(|v| v.as_str())
        .unwrap_or(RELEASES_URL)
        .to_owned();
    if tag.is_empty() {
        return UpdateState::Failed;
    }
    if version_newer(&tag, LAUNCHER_VERSION) {
        UpdateState::Newer {
            version: tag,
            url,
        }
    } else {
        UpdateState::Latest(tag)
    }
}

pub fn version_newer(candidate: &str, current: &str) -> bool {
    fn parts(v: &str) -> Vec<u64> {
        v.split(|c: char| c == '.' || c == '-' || c == '+')
            .filter_map(|p| p.parse::<u64>().ok())
            .collect()
    }
    let (a, b) = (parts(candidate), parts(current));
    for i in 0..a.len().max(b.len()) {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        if x != y {
            return x > y;
        }
    }
    false
}
