//! Language servers too big to ship with the IDE, downloaded once on request: a pinned
//! file, checked by its SHA-256, unpacked into the user's data folder and shared by
//! every Daedalus IDE on the computer.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use daedalus_ui::platform::env::Env;
use daedalus_ui::platform::process;

/// A file to download, as its makers published it.
#[derive(Debug)]
pub struct Pinned {
    pub id: &'static str,
    pub name: &'static str,
    pub version: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
    pub size: u64,
    /// The folder it is unpacked into, under `servers`.
    pub folder: &'static str,
    pub licence: &'static str,
    pub kind: Kind,
    /// A step after unpacking, in the folder before it is whole: fetching what the
    /// download itself resolves (`staging`, `final`).
    pub then: Option<Then>,
}

/// What the download is.
#[derive(Debug, Clone, Copy)]
pub enum Kind {
    /// A .tar.gz, unpacked as it is.
    TarGz,
    /// One gzipped program, put in the folder under this name.
    Program(&'static str),
}

#[derive(Debug, Clone, Copy)]
pub struct Then {
    /// What it downloads, about, for the offer.
    pub size: u64,
    pub run: fn(&Path, &Path) -> Result<(), String>,
}

impl Pinned {
    /// All it downloads, about.
    pub fn total(&self) -> u64 {
        self.size + self.then.map_or(0, |t| t.size)
    }
}

/// Written last, so a folder without it is not a whole server.
const WHOLE: &str = ".daedalus-whole";

/// The folder kept for all Daedalus IDEs: `<data>/Daedalus/servers`.
pub fn root(env: &Env) -> PathBuf {
    let shared = env.data.parent().map_or_else(|| env.data.clone(), Path::to_path_buf);
    shared.join("servers")
}

pub fn folder(env: &Env, p: &Pinned) -> PathBuf {
    root(env).join(p.folder)
}

pub fn installed(env: &Env, p: &Pinned) -> bool {
    folder(env, p).join(WHOLE).is_file()
}

pub fn remove(env: &Env, p: &Pinned) -> Result<(), String> {
    let dir = folder(env, p);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    Ok(())
}

/// A download in progress, followed from the UI.
#[derive(Clone)]
pub struct Fetch {
    pub pinned: &'static Pinned,
    pub done: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    /// `Some` when it ended: `Ok` with the server unpacked, or why not.
    result: Arc<Mutex<Option<Result<(), String>>>>,
}

impl Fetch {
    /// Downloads in the background into a part file that goes on from an earlier try.
    /// One window at a time: the others are told.
    pub fn start(env: &Env, pinned: &'static Pinned) -> Result<Self, String> {
        let dir = root(env);
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let lock = std::fs::File::create(dir.join(format!("{}.lock", pinned.folder))).map_err(|e| e.to_string())?;
        if lock.try_lock().is_err() {
            return Err(format!("Another Daedalus window is downloading {}.", pinned.name));
        }
        let f = Fetch {
            pinned,
            done: Arc::new(AtomicU64::new(0)),
            stop: Arc::new(AtomicBool::new(false)),
            result: Arc::new(Mutex::new(None)),
        };
        let (env, me) = (env.clone(), f.clone());
        std::thread::spawn(move || {
            let r = me.run(&env);
            drop(lock);
            if let Ok(mut slot) = me.result.lock() {
                *slot = Some(r);
            }
        });
        Ok(f)
    }

    pub fn cancel(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn ended(&self) -> Option<Result<(), String>> {
        self.result.lock().ok()?.clone()
    }

    /// From 0 to 1.
    pub fn part(&self) -> f32 {
        (self.done.load(Ordering::Relaxed) as f64 / self.pinned.size.max(1) as f64) as f32
    }

    fn run(&self, env: &Env) -> Result<(), String> {
        let p = self.pinned;
        if installed(env, p) {
            return Ok(());
        }
        let part = root(env).join(format!("{}.part", p.folder));
        if std::fs::metadata(&part).is_ok_and(|f| f.len() > p.size) {
            std::fs::remove_file(&part).ok();
        }
        if std::fs::metadata(&part).map_or(true, |f| f.len() < p.size) {
            self.fetch(env, &part)?;
        }
        let sum = sha256(&part)?;
        if sum != p.sha256 {
            std::fs::remove_file(&part).ok();
            return Err(format!(
                "{} came back changed (SHA-256 {sum}); it was not kept.",
                p.name
            ));
        }
        unpack(env, p, &part, &folder(env, p))?;
        std::fs::remove_file(&part).ok();
        self.done.store(p.size, Ordering::Relaxed);
        Ok(())
    }

    fn fetch(&self, env: &Env, part: &Path) -> Result<(), String> {
        let p = self.pinned;
        let out = part.as_os_str().to_owned();
        let (program, args): (PathBuf, Vec<std::ffi::OsString>) = if let Some(curl) = env.find("curl") {
            let args = [
                "--fail",
                "--location",
                "--silent",
                "--show-error",
                "--continue-at",
                "-",
                "--output",
            ];
            let mut a: Vec<std::ffi::OsString> = args.iter().map(Into::into).collect();
            a.extend([out, p.url.into()]);
            (curl, a)
        } else if let Some(wget) = env.find("wget") {
            let mut a: Vec<std::ffi::OsString> = ["--quiet", "--continue", "--output-document"]
                .iter()
                .map(Into::into)
                .collect();
            a.extend([out, p.url.into()]);
            (wget, a)
        } else {
            return Err("Neither curl nor wget is installed; one of them downloads the server.".into());
        };
        let mut child = process::quiet(&program, &args)?;
        loop {
            if self.stop.load(Ordering::Relaxed) {
                child.kill().ok();
                child.wait().ok();
                return Err("The download was stopped. The next one goes on from there.".into());
            }
            let now = std::fs::metadata(part).map_or(0, |f| f.len());
            self.done.store(now.min(p.size), Ordering::Relaxed);
            match child.try_wait() {
                Ok(Some(s)) if s.success() => return Ok(()),
                Ok(Some(_)) => {
                    let mut why = String::new();
                    if let Some(mut e) = child.stderr.take() {
                        std::io::Read::read_to_string(&mut e, &mut why).ok();
                    }
                    return Err(format!("{} did not download. {}", p.name, why.trim()));
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(200)),
                Err(e) => return Err(e.to_string()),
            }
        }
    }
}

/// Unpacks the download into a folder beside `to`, which becomes `to` only once it is
/// whole: a server is never half there.
fn unpack(env: &Env, p: &Pinned, archive: &Path, to: &Path) -> Result<(), String> {
    let staging = to.with_extension("unpacking");
    if staging.exists() {
        std::fs::remove_dir_all(&staging).map_err(|e| e.to_string())?;
    }
    std::fs::create_dir_all(&staging).map_err(|e| e.to_string())?;
    let done = match p.kind {
        Kind::TarGz => untar(env, archive, &staging),
        Kind::Program(name) => ungzip(env, archive, &staging.join(name)),
    }
    .and_then(|()| p.then.map_or(Ok(()), |t| (t.run)(&staging, to)));
    if let Err(e) = done {
        std::fs::remove_dir_all(&staging).ok();
        return Err(e);
    }
    std::fs::write(staging.join(WHOLE), "").map_err(|e| e.to_string())?;
    if to.exists() {
        std::fs::remove_dir_all(to).map_err(|e| e.to_string())?;
    }
    std::fs::rename(&staging, to).map_err(|e| e.to_string())
}

/// One gzipped program, by the system's gzip, made runnable.
fn ungzip(env: &Env, archive: &Path, to: &Path) -> Result<(), String> {
    let gzip = env
        .find("gzip")
        .ok_or("gzip is not installed; it unpacks the server.")?;
    let out = std::fs::File::create(to).map_err(|e| e.to_string())?;
    let status = std::process::Command::new(gzip)
        .arg("-dc")
        .arg(archive)
        .stdout(out)
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!("{} could not be unpacked.", archive.display()));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(to, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// A .tar.gz, by the system's tar.
fn untar(env: &Env, archive: &Path, staging: &Path) -> Result<(), String> {
    let tar = env.find("tar").ok_or("tar is not installed; it unpacks the server.")?;
    let args: Vec<std::ffi::OsString> = vec![
        "-xzf".into(),
        archive.as_os_str().to_owned(),
        "-C".into(),
        staging.as_os_str().to_owned(),
        // Links and owners from the archive are not trusted.
        "--no-same-owner".into(),
    ];
    let status = process::quiet(&tar, &args)?.wait().map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!("{} could not be unpacked.", archive.display()));
    }
    Ok(())
}

/// The SHA-256 of a file, by the system's sha256sum.
fn sha256(path: &Path) -> Result<String, String> {
    let out = process::tool("sha256sum", &[path.as_os_str()])?;
    out.split_whitespace()
        .next()
        .map(str::to_string)
        .ok_or_else(|| "sha256sum said nothing".to_string())
}
