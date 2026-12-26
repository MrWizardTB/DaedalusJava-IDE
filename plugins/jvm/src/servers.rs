//! The language servers of the JVM. They are downloaded once (see `fetch`) and started
//! through this program, which gives each project its own folder for their data.

use std::path::{Path, PathBuf};

use daedalus_ui::platform::env::Env;
use daedalus_ui::platform::ext::{Launch, ServerSpec};
use daedalus_ui::platform::project::Project;
use serde_json::{Value, json};

use crate::fetch::{self, Kind, Pinned, Then};
use crate::{build, jdk};

/// The argument that makes this program start a server instead of a window.
pub const HELPER: &str = "--daedalus-jvm-server";

/// Eclipse JDT Language Server, the Java server of Eclipse and of VS Code's Java.
pub static JDTLS: Pinned = Pinned {
    id: "jdtls",
    name: "Eclipse JDT Language Server",
    version: "1.64.0",
    url: "https://download.eclipse.org/jdtls/milestones/1.64.0/jdt-language-server-1.64.0-202612071418.tar.gz",
    sha256: "3621cbc4649c676873676bfde8bcf07bf3ed08da19e04bd98ab8aff5debdf6fd",
    size: 50_600_952,
    folder: "jdtls-1.64.0",
    licence: "Eclipse Public License 2.0",
    kind: Kind::TarGz,
    then: None,
};

/// The Java it needs at the least (since jdtls 1.63).
pub const JDTLS_JAVA: u32 = 25;

/// A Java runtime for the servers alone, for computers without Java 25: the user's
/// projects still build with the user's own JDK.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub static RUNTIME: Pinned = Pinned {
    id: "runtime",
    name: "Java 25 runtime for the language servers",
    version: "Temurin 25.0.5.1+2",
    url: "https://github.com/adoptium/temurin25-binaries/releases/download/jdk-25.0.5.1%2B2/OpenJDK25U-jre_x64_linux_hotspot_25.0.5.1_2.tar.gz",
    sha256: "2edef9e4f81ec5ee426d023336d4cfbd7b4644e99884e7a73a6a867b70b17acf",
    size: 61_751_939,
    folder: "runtime-25.0.5.1",
    licence: "GPL 2.0 with the Classpath Exception",
    kind: Kind::TarGz,
    then: None,
};

/// JetBrains' Kotlin language server: Kotlin's own analysis, with a runtime of its own.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub static KOTLIN: Pinned = Pinned {
    id: "kotlin",
    name: "Kotlin Language Server (JetBrains)",
    version: "271.4960.0",
    url: "https://download.jetbrains.com/language-server/kotlin-server/271.4960.0/kotlin-server-271.4960.0.tar.gz",
    sha256: "97f7b150f2e5fa99ef6839f9aa6c1d2a66a9abcce04b1a6d5ba1379f9ee5ebaf",
    size: 379_954_687,
    folder: "kotlin-271.4960.0",
    licence: "None in the archive; its repository (Kotlin/kotlin-lsp) is Apache 2.0, and it brings its own Java runtime",
    kind: Kind::TarGz,
    then: None,
};

/// Metals, the Scala language server: Coursier, pinned, fetches it from Maven Central
/// (each file checked by Coursier) into the folder, and its class path is kept.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub static METALS: Pinned = Pinned {
    id: "metals",
    name: "Metals, the Scala language server",
    version: "1.6.9 (by Coursier 2.1.27)",
    url: "https://github.com/coursier/coursier/releases/download/v2.1.27/cs-x86_64-pc-linux.gz",
    sha256: "9bf62b300a043260f39bc738ddb90dd02a1d2cc998931251614e1749d3231e07",
    size: 30_036_399,
    folder: "metals-1.6.9",
    licence: "Apache License 2.0",
    kind: Kind::Program("cs"),
    then: Some(Then {
        size: 134_000_000,
        run: fetch_metals,
    }),
};

const METALS_ARTIFACT: &str = "org.scalameta:metals_2.13:1.6.9";
const METALS_CLASSPATH: &str = "metals.classpath";

/// Coursier resolves Metals into the folder; the class path names where it will be.
fn fetch_metals(staging: &Path, at: &Path) -> Result<(), String> {
    let out = std::process::Command::new(staging.join("cs"))
        .args(["fetch", "--classpath", METALS_ARTIFACT])
        .env("COURSIER_CACHE", staging.join("cache"))
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("Coursier did not start: {e}"))?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr);
        let last = why.lines().last().unwrap_or_default();
        return Err(format!("Metals could not be fetched. {last}"));
    }
    let cp = String::from_utf8_lossy(&out.stdout)
        .trim()
        .replace(&*staging.to_string_lossy(), &at.to_string_lossy());
    std::fs::write(staging.join(METALS_CLASSPATH), cp).map_err(|e| e.to_string())
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub fn pinned() -> Vec<&'static Pinned> {
    vec![&JDTLS, &RUNTIME, &KOTLIN, &METALS]
}

#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
pub fn pinned() -> Vec<&'static Pinned> {
    vec![&JDTLS]
}

/// The downloaded runtime's java, when it is here.
fn runtime_java(env: &Env) -> Option<PathBuf> {
    let p = pinned().into_iter().find(|p| p.id == "runtime")?;
    if !fetch::installed(env, p) {
        return None;
    }
    // The archive holds one folder, named after the version.
    std::fs::read_dir(fetch::folder(env, p))
        .ok()?
        .flatten()
        .map(|e| {
            e.path()
                .join("bin")
                .join(if cfg!(windows) { "java.exe" } else { "java" })
        })
        .find(|j| j.is_file())
}

/// The java that runs the Java server: the user's own when new enough.
pub fn server_java(env: &Env) -> Option<PathBuf> {
    jdk::at_least(env, JDTLS_JAVA)
        .map(|j| j.java())
        .or_else(|| runtime_java(env))
}

pub fn all() -> Vec<ServerSpec> {
    vec![
        ServerSpec {
            id: "metals",
            name: "Scala",
            languages: &["scala"],
            launch: metals,
            options: |_, _| json!({"isHttpEnabled": false, "statusBarProvider": "off"}),
            settings: |section| {
                if section == "metals" {
                    metals_settings()
                } else {
                    Value::Null
                }
            },
            // Metals reads its settings when it is told them, too.
            push: &["metals"],
            missing: "Metals is downloaded once: Settings › Languages & Frameworks › JVM.",
            wanted: |p| build::holds(p, &["scala", "sc", "sbt"]),
            answer: metals_asks,
            ..ServerSpec::default()
        },
        ServerSpec {
            id: "kotlin",
            name: "Kotlin",
            languages: &["kotlin"],
            launch: kotlin,
            missing: "The Kotlin language server is downloaded once: Settings › Languages & Frameworks › JVM.",
            // Not `kts`: a Java build in build.gradle.kts is no Kotlin project.
            wanted: |p| build::holds(p, &["kt"]),
            ..ServerSpec::default()
        },
        ServerSpec {
            id: "jdtls",
            name: "Java",
            languages: &["java"],
            launch: jdtls,
            options: jdtls_options,
            settings: |section| {
                if section == "java" {
                    java_settings()
                } else {
                    Value::Null
                }
            },
            missing: "The Java language server is downloaded once: Settings › Languages & Frameworks › JVM.",
            // Kotlin and Scala projects have servers of their own.
            wanted: |p| build::holds(p, &["java"]),
            ..ServerSpec::default()
        },
    ]
}

/// The program of a downloaded server, inside the one folder its archive holds.
fn inside(env: &Env, id: &str, program: &str) -> Option<PathBuf> {
    let p = pinned().into_iter().find(|p| p.id == id)?;
    if !fetch::installed(env, p) {
        return None;
    }
    std::fs::read_dir(fetch::folder(env, p))
        .ok()?
        .flatten()
        .map(|e| e.path().join(program))
        .find(|j| j.is_file())
}

/// Metals on the user's Java (17 or newer) or the downloaded runtime.
fn metals(env: &Env) -> Option<Launch> {
    let cp = inside_file(env, "metals", METALS_CLASSPATH)?;
    let cp = std::fs::read_to_string(cp).ok()?;
    let java = jdk::at_least(env, 17).map(|j| j.java()).or_else(|| runtime_java(env))?;
    Some(Launch::new(
        java,
        &[
            "-Xss4m",
            "-Xms100m",
            "-Xmx1G",
            "-cp",
            cp.trim(),
            "scala.meta.metals.Main",
        ],
    ))
}

/// Metals asks before importing a build: yes, that is what the IDE is for. Its other
/// questions (a web page for its doctor, and the like) are passed by.
fn metals_asks(method: &str, params: &Value) -> Option<Value> {
    if method != "window/showMessageRequest" {
        return None;
    }
    // "Import build" for a new build, "Import changes" when it changed.
    let actions = params["actions"].as_array()?;
    let import = actions
        .iter()
        .find(|a| a["title"].as_str().is_some_and(|t| t.starts_with("Import")));
    Some(import.cloned().unwrap_or(Value::Null))
}

/// A file a download keeps at its top.
fn inside_file(env: &Env, id: &str, name: &str) -> Option<PathBuf> {
    let p = pinned().into_iter().find(|p| p.id == id)?;
    let f = fetch::folder(env, p).join(name);
    (fetch::installed(env, p) && f.is_file()).then_some(f)
}

/// This program, asked to start the Kotlin server in the project's folder.
fn kotlin(env: &Env) -> Option<Launch> {
    let server = inside(env, "kotlin", "bin/intellij-server")?;
    let me = std::env::current_exe().ok()?;
    let cache = env.cache.join("kotlin");
    Some(Launch::new(
        me,
        &[
            HELPER,
            "kotlin",
            &server.to_string_lossy(),
            &cache.to_string_lossy(),
            "-",
        ],
    ))
}

/// This program, asked to start jdtls in the project's folder.
fn jdtls(env: &Env) -> Option<Launch> {
    if !fetch::installed(env, &JDTLS) {
        return None;
    }
    let java = server_java(env)?;
    let me = std::env::current_exe().ok()?;
    let home = fetch::folder(env, &JDTLS);
    let cache = env.cache.join("jdtls");
    Some(Launch::new(
        me,
        &[
            HELPER,
            "jdtls",
            &home.to_string_lossy(),
            &cache.to_string_lossy(),
            &java.to_string_lossy(),
        ],
    ))
}

fn jdtls_options(env: &Env, _root: &Path) -> Value {
    json!({
        "settings": {"java": java_settings_for(env)},
        "extendedClientCapabilities": {
            "progressReportProvider": false,
            "classFileContentsSupport": false,
            "overrideMethodsPromptSupport": false,
            "advancedOrganizeImportsSupport": false,
            "generateToStringPromptSupport": false,
            "resolveAdditionalTextEditsSupport": true,
        },
    })
}

/// What Metals shows between the words (Settings › Editor › Inlay Hints says which
/// of them the editor shows): the types it worked out, and those of generic calls.
fn metals_settings() -> Value {
    let on = json!({"enable": true});
    json!({
        "inlayHints": {
            "inferredTypes": on,
            "typeParameters": on,
            "implicitArguments": {"enable": false},
            "implicitConversions": {"enable": false},
            "hintsInPatternMatch": {"enable": false},
        },
    })
}

fn java_settings() -> Value {
    java_settings_for(&Env::default())
}

/// What jdtls is told: the JDKs of this computer by the names Java gives its versions,
/// so each project builds with the Java it asks for.
fn java_settings_for(env: &Env) -> Value {
    let chosen = jdk::chosen(env);
    let mut runtimes: Vec<Value> = Vec::new();
    for j in jdk::all(env).into_iter().filter(|j| j.compiler) {
        let name = if j.major <= 8 {
            format!("JavaSE-1.{}", j.major)
        } else {
            format!("JavaSE-{}", j.major)
        };
        if runtimes.iter().any(|r| r["name"] == name.as_str()) {
            continue;
        }
        let default = chosen.as_ref().is_some_and(|c| c.home == j.home);
        runtimes.push(json!({"name": name, "path": j.home, "default": default}));
    }
    json!({
        "configuration": {"runtimes": runtimes, "updateBuildConfiguration": "automatic"},
        // Eclipse's .project and .classpath stay out of the user's project.
        "import": {"generatesMetadataFilesAtProjectRoot": false, "gradle": {"enabled": true}, "maven": {"enabled": true}},
        "autobuild": {"enabled": true},
        "inlayHints": {"parameterNames": {"enabled": "literals"}},
        "signatureHelp": {"enabled": true},
        "contentProvider": {"preferred": "fernflower"},
        "codeGeneration": {"generateComments": false, "useBlocks": true},
        "completion": {"guessMethodArguments": "insertBestGuessedArguments"},
        "format": {"enabled": true},
        "saveActions": {"organizeImports": false},
    })
}

/// FNV-1a of the project's whole path: two projects of the same name never share data.
fn fnv(text: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// Where a server keeps what it learnt about one project.
fn data_dir(cache: &Path, project: &Path) -> PathBuf {
    let name = project.file_name().unwrap_or_default().to_string_lossy();
    let safe: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(32)
        .collect();
    cache.join(format!("{safe}-{:016x}", fnv(&project.to_string_lossy())))
}

/// Starts a server in place of this program, when the arguments ask for one: `Some`
/// with the code to end with.
pub fn helper(args: &[String]) -> Option<i32> {
    if args.first().map(String::as_str) != Some(HELPER) {
        return None;
    }
    Some(match run_helper(&args[1..]) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("{e}");
            1
        }
    })
}

fn run_helper(args: &[String]) -> Result<i32, String> {
    let [which, home, cache, java] = args else {
        return Err(format!("{HELPER} wants: SERVER HOME CACHE JAVA"));
    };
    let project = std::env::current_dir().map_err(|e| e.to_string())?;
    let (home, cache) = (PathBuf::from(home), PathBuf::from(cache));
    let (program, args) = match which.as_str() {
        "jdtls" => (java.clone(), jdtls_args(&home, &cache, &project)?),
        // `home` is the server's own program; it brings its runtime.
        "kotlin" => (home.to_string_lossy().into_owned(), kotlin_args(&cache, &project)),
        other => return Err(format!("No server is called {other}.")),
    };
    let java = &program;
    let mut c = std::process::Command::new(java);
    c.args(&args);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // In this process's place: the IDE talks to the server itself and ends it.
        let e = c.exec();
        Err(format!("{java} did not start: {e}"))
    }
    #[cfg(not(unix))]
    {
        let s = c.status().map_err(|e| format!("{java} did not start: {e}"))?;
        Ok(s.code().unwrap_or(1))
    }
}

/// One system folder per project (the server locks it); no usage data sent.
fn kotlin_args(cache: &Path, project: &Path) -> Vec<String> {
    vec![
        "--stdio".into(),
        format!("--system-path={}", data_dir(cache, project).display()),
        "--data-sharing=none".into(),
    ]
}

fn jdtls_args(home: &Path, cache: &Path, project: &Path) -> Result<Vec<String>, String> {
    let plugins = home.join("plugins");
    let launcher = std::fs::read_dir(&plugins)
        .map_err(|e| format!("{}: {e}", plugins.display()))?
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            let n = p.file_name().unwrap_or_default().to_string_lossy();
            n.starts_with("org.eclipse.equinox.launcher_") && n.ends_with(".jar")
        })
        .ok_or("The Java language server is not whole: download it again in Settings.")?;
    let config = if cfg!(windows) {
        "config_win"
    } else if cfg!(target_os = "macos") {
        if cfg!(target_arch = "aarch64") {
            "config_mac_arm"
        } else {
            "config_mac"
        }
    } else if cfg!(target_arch = "aarch64") {
        "config_linux_arm"
    } else {
        "config_linux"
    };
    let s = |p: &Path| p.to_string_lossy().into_owned();
    Ok(vec![
        "-Declipse.application=org.eclipse.jdt.ls.core.id1".into(),
        "-Dosgi.bundles.defaultStartLevel=4".into(),
        "-Declipse.product=org.eclipse.jdt.ls.core.product".into(),
        "-Dosgi.checkConfiguration=true".into(),
        format!("-Dosgi.sharedConfiguration.area={}", s(&home.join(config))),
        "-Dosgi.sharedConfiguration.area.readOnly=true".into(),
        "-Dosgi.configuration.cascaded=true".into(),
        "-Dlog.level=WARNING".into(),
        // Eclipse's .project, .classpath and .settings stay out of the user's project;
        // jdtls reads this one from the command line, not from its settings.
        "-Djava.import.generatesMetadataFilesAtProjectRoot=false".into(),
        // Memory is kept small: it grows to the limit only for large projects.
        "-Xms128m".into(),
        "-Xmx1G".into(),
        "-XX:+UseParallelGC".into(),
        "-XX:GCTimeRatio=4".into(),
        "-XX:AdaptiveSizePolicyWeight=90".into(),
        "-Dsun.zip.disableMemoryMapping=true".into(),
        "--add-modules=ALL-SYSTEM".into(),
        "--add-opens".into(),
        "java.base/java.util=ALL-UNNAMED".into(),
        "--add-opens".into(),
        "java.base/java.lang=ALL-UNNAMED".into(),
        "-jar".into(),
        s(&launcher),
        "-configuration".into(),
        s(&cache.join("config")),
        "-data".into(),
        s(&data_dir(cache, project)),
    ])
}

/// What this project needs that is not downloaded yet: its servers, and the runtime
/// they run on when this computer has no Java new enough.
pub fn wanted_missing(p: &Project, env: &Env) -> Vec<&'static Pinned> {
    let wants = |id: &str| all().iter().any(|spec| spec.id == id && (spec.wanted)(p));
    let mut out: Vec<&'static Pinned> = Vec::new();
    for s in pinned() {
        let needed = match s.id {
            "runtime" => {
                (wants("jdtls") && jdk::at_least(env, JDTLS_JAVA).is_none())
                    || (wants("metals") && jdk::at_least(env, 17).is_none())
            }
            id => wants(id),
        };
        if needed && !fetch::installed(env, s) {
            out.push(s);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metals_imports_whatever_it_asks() {
        let ask = |m: &str, titles: &[&str]| {
            let actions: Vec<Value> = titles.iter().map(|t| json!({"title": t})).collect();
            metals_asks("window/showMessageRequest", &json!({"message": m, "actions": actions}))
        };
        let new = ask(
            "New Maven workspace detected, would you like to import the build?",
            &["Import build", "Not now"],
        );
        assert_eq!(new, Some(json!({"title": "Import build"})));
        let changed = ask("sbt build needs to be re-imported", &["Import changes", "Dismiss"]);
        assert_eq!(changed, Some(json!({"title": "Import changes"})));
        assert_eq!(ask("Http server is required", &["Start", "Not now"]), Some(Value::Null));
        assert_eq!(metals_asks("workspace/other", &json!({})), None);
    }

    #[test]
    fn each_project_has_its_own_data() {
        let c = Path::new("/c");
        let a = data_dir(c, Path::new("/home/a/shop"));
        let b = data_dir(c, Path::new("/home/b/shop"));
        assert_ne!(a, b);
        assert!(a.file_name().unwrap().to_string_lossy().starts_with("shop-"));
        assert_eq!(a, data_dir(c, Path::new("/home/a/shop")));
    }

    #[test]
    fn the_helper_answers_only_its_own_argument() {
        assert_eq!(helper(&["--other".into()]), None);
        assert_eq!(helper(&[HELPER.into(), "x".into()]), Some(1));
    }

    #[test]
    fn jdtls_is_started_with_a_place_for_each_project() {
        let home = std::env::temp_dir().join(format!("daedalus-jdtls-{}", std::process::id()));
        std::fs::create_dir_all(home.join("plugins")).unwrap();
        std::fs::write(home.join("plugins/org.eclipse.equinox.launcher_1.8.0.v1.jar"), "").unwrap();
        let a = jdtls_args(&home, Path::new("/cache"), Path::new("/p/shop")).unwrap();
        let data = a.iter().position(|x| x == "-data").unwrap();
        assert!(a[data + 1].starts_with("/cache/shop-"));
        assert!(
            a.iter()
                .any(|x| x.ends_with("org.eclipse.equinox.launcher_1.8.0.v1.jar"))
        );
        std::fs::remove_dir_all(&home).ok();
    }
}
