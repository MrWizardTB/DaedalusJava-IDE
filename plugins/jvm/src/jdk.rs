//! The JDKs on this computer: where they are and which Java each one is.

use std::path::{Path, PathBuf};
use std::sync::RwLock;

use daedalus_ui::platform::env::Env;

/// The setting that names the JDK the user chose (its folder); empty is "the newest".
pub const SETTING: &str = "jvm.jdk";

/// What the user chose, kept here for the language servers, which see only `Env`.
static CHOSEN: RwLock<Option<PathBuf>> = RwLock::new(None);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Jdk {
    /// The folder that holds `bin/java`.
    pub home: PathBuf,
    /// "21.0.13", as its `release` file says.
    pub version: String,
    pub major: u32,
    /// Who made it, when it says ("Eclipse Adoptium", "Ubuntu").
    pub vendor: String,
    /// It has `javac`: a JDK, not only a runtime.
    pub compiler: bool,
}

fn exe(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

impl Jdk {
    pub fn java(&self) -> PathBuf {
        self.home.join("bin").join(exe("java"))
    }

    /// A JDK at `home`, when there is one.
    pub fn at(home: &Path) -> Option<Self> {
        if !home.join("bin").join(exe("java")).is_file() {
            return None;
        }
        let release = std::fs::read_to_string(home.join("release")).unwrap_or_default();
        let field = |key: &str| {
            release.lines().find_map(|l| {
                let v = l.strip_prefix(key)?.strip_prefix('=')?;
                Some(v.trim().trim_matches('"').to_string())
            })
        };
        let version = field("JAVA_VERSION")?;
        Some(Self {
            home: home.to_path_buf(),
            major: major(&version)?,
            version,
            vendor: field("IMPLEMENTOR").unwrap_or_default(),
            compiler: home.join("bin").join(exe("javac")).is_file(),
        })
    }

    /// "Java 21 (Ubuntu) — /usr/lib/jvm/java-21-openjdk-amd64".
    pub fn label(&self, env: &Env) -> String {
        let who = if self.vendor.is_empty() {
            String::new()
        } else {
            format!(" ({})", self.vendor)
        };
        format!("Java {}{who} — {}", self.version, env.short(&self.home))
    }
}

/// "1.8.0_402" is Java 8; "21.0.13" is 21; "25" is 25.
pub fn major(version: &str) -> Option<u32> {
    let mut parts = version.split(['.', '_', '-', '+']);
    let first: u32 = parts.next()?.parse().ok()?;
    if first == 1 {
        return parts.next()?.parse().ok();
    }
    Some(first)
}

/// Folders where JDKs are kept, each holding one JDK per folder.
fn places(env: &Env) -> Vec<PathBuf> {
    let h = &env.home;
    let mut out = vec![
        PathBuf::from("/usr/lib/jvm"),
        PathBuf::from("/usr/java"),
        PathBuf::from("/opt/java"),
        PathBuf::from("/opt/jdk"),
        PathBuf::from("/Library/Java/JavaVirtualMachines"),
        h.join("Library/Java/JavaVirtualMachines"),
        h.join(".sdkman/candidates/java"),
        h.join(".jdks"),
        h.join(".asdf/installs/java"),
        h.join(".local/share/mise/installs/java"),
        h.join(".gradle/jdks"),
    ];
    if let Some(p) = std::env::var_os("ProgramFiles") {
        for vendor in [
            "Java",
            "Eclipse Adoptium",
            "Microsoft",
            "Zulu",
            "Amazon Corretto",
            "BellSoft",
        ] {
            out.push(PathBuf::from(&p).join(vendor));
        }
    }
    out
}

/// Every JDK found, the newest first, each once.
pub fn all(env: &Env) -> Vec<Jdk> {
    let mut homes: Vec<PathBuf> = Vec::new();
    if let Some(h) = std::env::var_os("JAVA_HOME") {
        homes.push(PathBuf::from(h));
    }
    // The java on the PATH, through its links, to its home.
    if let Some(j) = env.find("java").and_then(|j| j.canonicalize().ok())
        && let Some(home) = j.parent().and_then(Path::parent)
    {
        homes.push(home.to_path_buf());
    }
    for place in places(env) {
        let Ok(list) = std::fs::read_dir(&place) else { continue };
        for e in list.flatten() {
            let p = e.path();
            // macOS keeps the home inside Contents/Home.
            let mac = p.join("Contents/Home");
            homes.push(if mac.is_dir() { mac } else { p });
        }
    }
    let mut out: Vec<Jdk> = Vec::new();
    for h in homes {
        let real = h.canonicalize().unwrap_or(h);
        if out.iter().any(|j| j.home == real) {
            continue;
        }
        if let Some(j) = Jdk::at(&real) {
            out.push(j);
        }
    }
    out.sort_by(|a, b| b.major.cmp(&a.major).then_with(|| b.version.cmp(&a.version)));
    if let Ok(mut f) = FOUND.write() {
        *f = out.iter().map(|j| j.home.to_string_lossy().into_owned()).collect();
    }
    out
}

/// The homes the last look found, for places with no `Env` at hand (a run
/// configuration's choices).
static FOUND: std::sync::RwLock<Vec<String>> = std::sync::RwLock::new(Vec::new());

pub fn found() -> Vec<String> {
    FOUND.read().map(|f| f.clone()).unwrap_or_default()
}

/// The JDK the user chose, or the newest with a compiler, or the newest.
pub fn chosen(env: &Env) -> Option<Jdk> {
    let wanted = CHOSEN.read().ok().and_then(|c| c.clone());
    if let Some(j) = wanted.as_deref().and_then(Jdk::at) {
        return Some(j);
    }
    let all = all(env);
    all.iter().find(|j| j.compiler).or(all.first()).cloned()
}

/// A JDK of at least `major` to run a tool on: the chosen one when it is new enough.
pub fn at_least(env: &Env, major: u32) -> Option<Jdk> {
    if let Some(j) = chosen(env).filter(|j| j.major >= major) {
        return Some(j);
    }
    all(env).into_iter().find(|j| j.major >= major)
}

/// Keeps the user's choice where the servers can read it.
pub fn remember(setting: Option<&String>) {
    let home = setting.filter(|s| !s.is_empty()).map(PathBuf::from);
    if let Ok(mut c) = CHOSEN.write()
        && *c != home
    {
        *c = home;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_name_their_java() {
        assert_eq!(major("1.8.0_402"), Some(8));
        assert_eq!(major("21.0.13"), Some(21));
        assert_eq!(major("25"), Some(25));
        assert_eq!(major("17-ea"), Some(17));
        assert_eq!(major("x"), None);
    }

    #[test]
    fn a_jdk_is_read_from_its_release_file() {
        let dir = std::env::temp_dir().join(format!("daedalus-jdk-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        std::fs::write(dir.join("bin").join(exe("java")), "").unwrap();
        std::fs::write(
            dir.join("release"),
            "IMPLEMENTOR=\"Eclipse Adoptium\"\nJAVA_VERSION=\"17.0.9\"\n",
        )
        .unwrap();
        let j = Jdk::at(&dir).unwrap();
        assert_eq!(
            (j.major, j.version.as_str(), j.vendor.as_str(), j.compiler),
            (17, "17.0.9", "Eclipse Adoptium", false)
        );
        std::fs::remove_dir_all(&dir).ok();
    }
}
