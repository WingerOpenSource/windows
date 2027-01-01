//! Proton support for Linux: finding an installed build, starting the game with it
//! and installing GE-Proton when nothing suitable is available.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

use sha2::{Digest, Sha256};

use crate::config;
use wdps_ui::{tr, trf};

const GE_LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/GloriousEggroll/proton-ge-custom/releases/latest";

/// Kinds of Proton builds, worst to best.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    /// Valve's Experimental, Hotfix and Next branches.
    Testing,
    /// Distribution and community builds.
    Other,
    /// Numbered Valve releases.
    Stable,
    GloriousEggroll,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proton {
    pub name: String,
    pub dir: PathBuf,
}

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

/// GE-Proton builds downloaded by the launcher.
fn own_tools_dir() -> PathBuf {
    config::data_dir().join("proton")
}

/// Windows environment of the game (saves live here, so it outlives the game files).
fn prefix_dir() -> PathBuf {
    config::data_dir().join("prefix")
}

pub fn log_path() -> PathBuf {
    config::data_dir().join("proton.log")
}

/// Steam installations: native, Flatpak and Snap.
fn steam_roots() -> Vec<PathBuf> {
    let home = home();
    let mut roots: Vec<PathBuf> = Vec::new();
    for rel in [
        ".steam/root",
        ".steam/steam",
        ".local/share/Steam",
        ".var/app/com.valvesoftware.Steam/.local/share/Steam",
        ".var/app/com.valvesoftware.Steam/data/Steam",
        "snap/steam/common/.local/share/Steam",
    ] {
        if let Ok(p) = home.join(rel).canonicalize() {
            if p.is_dir() && !roots.contains(&p) {
                roots.push(p);
            }
        }
    }
    roots
}

/// Library paths listed in Steam's libraryfolders.vdf.
fn parse_library_folders(vdf: &str) -> Vec<PathBuf> {
    vdf.lines()
        .filter_map(|line| {
            let value = line.trim().strip_prefix("\"path\"")?.trim();
            let value = value.strip_prefix('"')?.strip_suffix('"')?;
            Some(PathBuf::from(value.replace("\\\\", "\\")))
        })
        .collect()
}

/// Folders whose direct children may be Proton builds.
fn search_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![own_tools_dir()];
    for root in steam_roots() {
        dirs.push(root.join("compatibilitytools.d"));
        dirs.push(root.join("steamapps/common"));
        if let Ok(vdf) = fs::read_to_string(root.join("steamapps/libraryfolders.vdf")) {
            dirs.extend(
                parse_library_folders(&vdf)
                    .into_iter()
                    .map(|p| p.join("steamapps/common")),
            );
        }
    }
    if let Some(extra) = std::env::var_os("STEAM_EXTRA_COMPAT_TOOLS_PATHS") {
        dirs.extend(std::env::split_paths(&extra));
    }
    dirs.push("/usr/local/share/steam/compatibilitytools.d".into());
    dirs.push("/usr/share/steam/compatibilitytools.d".into());
    dirs
}

fn is_proton_dir(dir: &Path) -> bool {
    dir.join("proton").is_file()
        && dir.join("toolmanifest.vdf").is_file()
        && (dir.join("files").is_dir() || dir.join("dist").is_dir())
}

/// Sort key: build kind first, then its version.
fn rank(name: &str) -> (Kind, Vec<u64>) {
    let lower = name.to_ascii_lowercase();
    let base = lower
        .trim_end_matches("-x86_64")
        .trim_end_matches("-aarch64");
    let version: Vec<u64> = base
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|p| p.parse().ok())
        .collect();
    let kind = if base.starts_with("ge-proton") || base.contains("-ge-") {
        Kind::GloriousEggroll
    } else if base
        .strip_prefix("proton ")
        .is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit()))
    {
        Kind::Stable
    } else if base.starts_with("proton ") {
        Kind::Testing
    } else {
        Kind::Other
    };
    (kind, version)
}

fn matches_arch(name: &str) -> bool {
    let arm_build = name.contains("aarch64") || name.contains("arm64");
    arm_build == (std::env::consts::ARCH == "aarch64") || !arm_build
}

fn best_in(dirs: &[PathBuf]) -> Option<Proton> {
    dirs.iter()
        .filter_map(|d| fs::read_dir(d).ok())
        .flat_map(|entries| entries.flatten())
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let dir = entry.path();
            (!name.starts_with('.') && matches_arch(&name) && is_proton_dir(&dir))
                .then_some(Proton { name, dir })
        })
        .max_by_key(|p| rank(&p.name))
}

/// Best installed Proton: GE-Proton, then Valve's stable releases, then anything else.
/// `PROTONPATH` overrides the choice.
pub fn find() -> Option<Proton> {
    if let Some(dir) = std::env::var_os("PROTONPATH").map(PathBuf::from) {
        if is_proton_dir(&dir) {
            let name = dir
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            return Some(Proton { name, dir });
        }
    }
    best_in(&search_dirs())
}

fn find_in_path(program: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|d| d.join(program))
        .find(|p| p.is_file())
}

/// Builds the command that runs `exe` with `proton`.
///
/// umu-run is used when available because it also provides the Steam Linux Runtime
/// Proton is built against; otherwise Proton's own script is started directly.
pub fn command(proton: &Proton, exe: &Path) -> io::Result<Command> {
    let prefix = prefix_dir();
    fs::create_dir_all(&prefix)?;
    // Same layout that umu-run creates, so both ways of starting share one prefix.
    let pfx = prefix.join("pfx");
    if fs::symlink_metadata(&pfx).is_err() {
        std::os::unix::fs::symlink(&prefix, &pfx)?;
    }

    let mut cmd = if let Some(umu) = find_in_path("umu-run") {
        let mut c = Command::new(umu);
        c.env("PROTONPATH", &proton.dir)
            .env("WINEPREFIX", &prefix)
            .env("GAMEID", "umu-default");
        c
    } else {
        let client = steam_roots()
            .into_iter()
            .next()
            .unwrap_or_else(config::data_dir);
        let mut c = Command::new(proton.dir.join("proton"));
        c.arg("waitforexitandrun")
            .env("STEAM_COMPAT_DATA_PATH", &prefix)
            .env("STEAM_COMPAT_CLIENT_INSTALL_PATH", client);
        c
    };
    cmd.arg(exe);

    // Geode is loaded through a proxy XInput DLL next to the game; without the
    // override Wine would pick its built-in one and mods would not start.
    let mut overrides = std::env::var("WINEDLLOVERRIDES").unwrap_or_default();
    if !overrides.is_empty() {
        overrides.push(';');
    }
    overrides.push_str("xinput1_4,xinput9_1_0=n,b");
    cmd.env("WINEDLLOVERRIDES", overrides);

    let log = fs::File::create(log_path())?;
    cmd.stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log);
    // Keep the game alive when the launcher's terminal is closed or interrupted.
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    Ok(cmd)
}

pub enum InstallError {
    Cancelled,
    Network(String),
    Disk(String),
}

pub enum Progress {
    Download { done: u64, total: u64 },
    Extract { done: u64, total: u64 },
}

#[derive(Debug, PartialEq, Eq)]
struct Asset {
    name: String,
    url: String,
    size: u64,
    sha256: String,
}

/// Picks the archive for `arch` from a GitHub release description.
fn pick_asset(release: &serde_json::Value, arch: &str) -> Option<Asset> {
    let tag = release.get("tag_name")?.as_str()?;
    let assets = release.get("assets")?.as_array()?;
    // Older releases had no architecture suffix for x86_64.
    let mut names = vec![format!("{tag}-{arch}.tar.gz")];
    if arch == "x86_64" {
        names.push(format!("{tag}.tar.gz"));
    }
    names.iter().find_map(|name| {
        let a = assets
            .iter()
            .find(|a| a.get("name").and_then(|n| n.as_str()) == Some(name))?;
        Some(Asset {
            name: name.clone(),
            url: a.get("browser_download_url")?.as_str()?.to_owned(),
            size: a.get("size")?.as_u64()?,
            sha256: a
                .get("digest")?
                .as_str()?
                .strip_prefix("sha256:")?
                .to_ascii_lowercase(),
        })
    })
}

/// Downloads the latest GE-Proton, verifies it and unpacks it into the launcher's folder.
pub fn install_latest(
    client: &reqwest::blocking::Client,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(Progress),
) -> Result<(), InstallError> {
    let net = |e: reqwest::Error| InstallError::Network(trf!("Нет связи с GitHub: {e}", "Cannot reach GitHub: {e}"));
    let text = client
        .get(GE_LATEST_RELEASE_URL)
        .header("Accept", "application/vnd.github+json")
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.text())
        .map_err(net)?;
    let asset = serde_json::from_str(&text)
        .ok()
        .and_then(|json| pick_asset(&json, std::env::consts::ARCH))
        .ok_or_else(|| {
            InstallError::Network(tr!(
                "В последнем релизе GE-Proton нет подходящего архива",
                "The latest GE-Proton release has no suitable archive"
            ).into())
        })?;
    install_asset(client, &asset, &own_tools_dir(), cancel, progress)
}

fn install_asset(
    client: &reqwest::blocking::Client,
    asset: &Asset,
    tools: &Path,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(Progress),
) -> Result<(), InstallError> {
    let staging = tools.join(".staging");
    let result = (|| {
        let _ = fs::remove_dir_all(&staging);
        fs::create_dir_all(&staging).map_err(disk)?;
        // The unpacked build is roughly three times larger than the archive.
        let needed = asset.size.saturating_mul(4);
        if let Some((free, _)) = crate::win::disk_space(&staging) {
            if free < needed {
                return Err(InstallError::Disk(trf!(
                    "Недостаточно места на диске: нужно {}, свободно {}",
                    "Not enough disk space: {} needed, {} free",
                    config::format_bytes(needed),
                    config::format_bytes(free)
                )));
            }
        }
        let archive = staging.join("proton.tar.gz");
        download(client, asset, &archive, cancel, progress)?;
        let unpacked = staging.join("unpacked");
        extract(&archive, &unpacked, cancel, progress)?;

        let built = fs::read_dir(&unpacked)
            .map_err(disk)?
            .flatten()
            .map(|e| e.path())
            .find(|p| is_proton_dir(p))
            .ok_or_else(|| InstallError::Network(tr!(
                "В архиве не найден Proton",
                "Proton was not found in the archive"
            ).into()))?;
        let target = tools.join(built.file_name().unwrap_or_default());
        let _ = fs::remove_dir_all(&target);
        fs::rename(&built, &target).map_err(disk)
    })();
    let _ = fs::remove_dir_all(&staging);
    result
}

fn disk(e: io::Error) -> InstallError {
    InstallError::Disk(e.to_string())
}

fn download(
    client: &reqwest::blocking::Client,
    asset: &Asset,
    dest: &Path,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(Progress),
) -> Result<(), InstallError> {
    let mut resp = client
        .get(&asset.url)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| InstallError::Network(trf!("Не удалось скачать {}: {e}", "Could not download {}: {e}", asset.name)))?;
    let mut file = fs::File::create(dest).map_err(disk)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 128 * 1024];
    let mut done = 0u64;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(InstallError::Cancelled);
        }
        let n = match resp.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(InstallError::Network(trf!("Загрузка прервалась: {e}", "The download was interrupted: {e}"))),
        };
        hasher.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(disk)?;
        done += n as u64;
        progress(Progress::Download {
            done,
            total: asset.size,
        });
    }
    let actual: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if actual != asset.sha256 {
        return Err(InstallError::Network(trf!(
            "Контрольная сумма {} не совпала, файл повреждён",
            "Checksum mismatch for {}: the file is corrupted",
            asset.name
        )));
    }
    Ok(())
}

/// Counts the bytes read from the compressed archive to report progress.
struct CountingReader<R> {
    inner: R,
    count: std::rc::Rc<std::cell::Cell<u64>>,
}

impl<R: Read> Read for CountingReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.count.set(self.count.get() + n as u64);
        Ok(n)
    }
}

fn extract(
    archive: &Path,
    dest: &Path,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(Progress),
) -> Result<(), InstallError> {
    fs::create_dir_all(dest).map_err(disk)?;
    let file = fs::File::open(archive).map_err(disk)?;
    let total = file.metadata().map_err(disk)?.len();
    let count = std::rc::Rc::new(std::cell::Cell::new(0));
    let reader = CountingReader {
        inner: file,
        count: count.clone(),
    };
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(reader));
    for entry in tar.entries().map_err(disk)? {
        if cancel.load(Ordering::Relaxed) {
            return Err(InstallError::Cancelled);
        }
        // unpack_in refuses entries that would land outside of `dest`.
        entry.and_then(|mut e| e.unpack_in(dest)).map_err(disk)?;
        progress(Progress::Extract {
            done: count.get(),
            total,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wdps-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn fake_proton(dir: &Path) {
        fs::create_dir_all(dir.join("files")).unwrap();
        fs::write(dir.join("proton"), "").unwrap();
        fs::write(dir.join("toolmanifest.vdf"), "").unwrap();
    }

    #[test]
    fn prefers_ge_then_stable_then_the_rest() {
        let order = [
            "GE-Proton11-12",
            "GE-Proton11-7-x86_64",
            "GE-Proton10-34",
            "Proton 10.0",
            "Proton 9.0 (Beta)",
            "proton-cachyos-slr",
            "Proton - Experimental",
        ];
        for pair in order.windows(2) {
            assert!(rank(pair[0]) > rank(pair[1]), "{} > {}", pair[0], pair[1]);
        }

        let dir = temp("rank");
        for name in order {
            fake_proton(&dir.join(name));
        }
        // Not a Proton build, although it sorts first by name.
        fs::create_dir_all(dir.join("GE-Proton99-1")).unwrap();
        assert_eq!(best_in(&[dir.clone()]).unwrap().name, "GE-Proton11-12");
        fs::remove_dir_all(dir).unwrap();
        assert_eq!(best_in(&[PathBuf::from("/nonexistent")]), None);
    }

    #[test]
    fn reads_steam_libraries() {
        let vdf = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"/mnt/My Games/SteamLibrary\"\n\t\t\"label\"\t\t\"\"\n\t}\n}\n";
        assert_eq!(
            parse_library_folders(vdf),
            vec![PathBuf::from("/mnt/My Games/SteamLibrary")]
        );
    }

    #[test]
    fn picks_archive_for_architecture() {
        let release = serde_json::json!({
            "tag_name": "GE-Proton11-20",
            "assets": [
                {"name": "GE-Proton11-20-aarch64.tar.gz", "size": 1, "digest": "sha256:aa", "browser_download_url": "arm"},
                {"name": "GE-Proton11-20-x86_64.tar.gz", "size": 2, "digest": "sha256:BB", "browser_download_url": "x86"},
            ]
        });
        let asset = pick_asset(&release, "x86_64").unwrap();
        assert_eq!((asset.url.as_str(), asset.sha256.as_str()), ("x86", "bb"));
        assert_eq!(pick_asset(&release, "aarch64").unwrap().url, "arm");
        assert_eq!(pick_asset(&release, "riscv64"), None);
    }

    #[test]
    fn installs_verified_archive_and_rejects_corrupt_one() {
        let dir = temp("install");
        let src = dir.join("src");
        fake_proton(&src.join("GE-Proton1-1"));
        fs::write(src.join("GE-Proton1-1/files/data"), "x").unwrap();
        let mut builder = tar::Builder::new(flate2::write::GzEncoder::new(
            Vec::new(),
            flate2::Compression::fast(),
        ));
        builder.append_dir_all(".", &src).unwrap();
        let bytes = builder.into_inner().unwrap().finish().unwrap();
        let sha256: String = Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let size = bytes.len() as u64;
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut stream = stream;
                let _ = stream.read(&mut [0u8; 4096]);
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    bytes.len()
                );
                let _ = stream.write_all(&bytes);
            }
        });

        let client = reqwest::blocking::Client::builder()
            .no_proxy()
            .build()
            .unwrap();
        let tools = dir.join("tools");
        let go = AtomicBool::new(false);
        let mut asset = Asset {
            name: "test".into(),
            url,
            size,
            sha256: "00".into(),
        };
        assert!(matches!(
            install_asset(&client, &asset, &tools, &go, &mut |_| {}),
            Err(InstallError::Network(_))
        ));
        assert_eq!(best_in(&[tools.clone()]), None);

        asset.sha256 = sha256;
        assert!(install_asset(&client, &asset, &tools, &go, &mut |_| {}).is_ok());
        assert_eq!(best_in(&[tools.clone()]).unwrap().name, "GE-Proton1-1");
        assert!(!tools.join(".staging").exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
