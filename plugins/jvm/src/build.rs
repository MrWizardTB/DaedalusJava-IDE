//! Which build a project has (Maven, Gradle, sbt, or none) and how to start it: the
//! project's own wrapper first, then the program on the PATH.

use std::path::{Path, PathBuf};

use daedalus_ui::platform::env::Env;
use daedalus_ui::platform::ext::Launch;
use daedalus_ui::platform::project::Project;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Maven,
    Gradle,
    Sbt,
}

impl Tool {
    pub fn name(self) -> &'static str {
        match self {
            Tool::Maven => "Maven",
            Tool::Gradle => "Gradle",
            Tool::Sbt => "sbt",
        }
    }

    /// Where to get it, for when it is not found.
    pub fn get(self) -> &'static str {
        match self {
            Tool::Maven => {
                "Install Maven (maven.apache.org, or your system's packages), or add the Maven Wrapper to the project."
            }
            Tool::Gradle => "Install Gradle (gradle.org), or add the Gradle Wrapper to the project.",
            Tool::Sbt => "Install sbt (scala-sbt.org).",
        }
    }
}

pub const GRADLE_FILES: &[&str] = &[
    "build.gradle",
    "build.gradle.kts",
    "settings.gradle",
    "settings.gradle.kts",
];

/// The build of a project, by the files at its root.
pub fn tool(p: &Project) -> Option<Tool> {
    tool_in(&p.root)
}

pub fn tool_in(root: &Path) -> Option<Tool> {
    if root.join("pom.xml").is_file() {
        Some(Tool::Maven)
    } else if GRADLE_FILES.iter().any(|f| root.join(f).is_file()) {
        Some(Tool::Gradle)
    } else if root.join("build.sbt").is_file() {
        Some(Tool::Sbt)
    } else {
        None
    }
}

/// The program that builds the project: its wrapper, or the one on the PATH.
pub fn program(p: &Project, env: &Env, tool: Tool) -> Result<PathBuf, String> {
    let (wrapper, name) = match tool {
        Tool::Maven => (if cfg!(windows) { "mvnw.cmd" } else { "mvnw" }, "mvn"),
        Tool::Gradle => (if cfg!(windows) { "gradlew.bat" } else { "gradlew" }, "gradle"),
        Tool::Sbt => ("", "sbt"),
    };
    let own = p.root.join(wrapper);
    if !wrapper.is_empty() && own.is_file() {
        return Ok(own);
    }
    env.find(name)
        .ok_or_else(|| format!("{} was not found. {}", tool.name(), tool.get()))
}

/// The build tool with these arguments, in the project's folder, with the chosen JDK.
pub fn launch(p: &Project, env: &Env, tool: Tool, args: &[&str]) -> Result<Launch, String> {
    let mut l = Launch::new(program(p, env, tool)?, args);
    if let Some(jdk) = crate::jdk::chosen(env) {
        l.env
            .push(("JAVA_HOME".into(), jdk.home.to_string_lossy().into_owned()));
    }
    Ok(l)
}

/// Files of these extensions somewhere in the project, looked for no deeper than
/// `depth` folders and never in what is built or hidden.
pub fn has_files(root: &Path, extensions: &[&str], depth: usize) -> bool {
    let Ok(list) = std::fs::read_dir(root) else {
        return false;
    };
    let mut dirs = Vec::new();
    for e in list.flatten() {
        let name = e.file_name();
        let name = name.to_string_lossy();
        let Ok(kind) = e.file_type() else { continue };
        if kind.is_dir() {
            if depth > 0
                && !name.starts_with('.')
                && !matches!(name.as_ref(), "target" | "build" | "out" | "node_modules")
            {
                dirs.push(e.path());
            }
        } else if let Some((_, ext)) = name.rsplit_once('.')
            && extensions.contains(&ext)
        {
            return true;
        }
    }
    dirs.iter().any(|d| has_files(d, extensions, depth - 1))
}

/// Does the project hold code of this language (`java`, `kt`, `scala`)?
pub fn holds(p: &Project, extensions: &[&str]) -> bool {
    has_files(&p.root, extensions, 8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_build_is_known_by_its_file_and_code_by_its_extension() {
        let root = std::env::temp_dir().join(format!("daedalus-build-{}", std::process::id()));
        std::fs::create_dir_all(root.join("src/main/java/a")).unwrap();
        std::fs::create_dir_all(root.join("target/classes")).unwrap();
        std::fs::write(root.join("target/classes/X.kt"), "").unwrap();
        assert_eq!(tool_in(&root), None);
        std::fs::write(root.join("build.gradle.kts"), "").unwrap();
        assert_eq!(tool_in(&root), Some(Tool::Gradle));
        std::fs::write(root.join("pom.xml"), "").unwrap();
        assert_eq!(tool_in(&root), Some(Tool::Maven));
        assert!(!has_files(&root, &["java"], 8));
        std::fs::write(root.join("src/main/java/a/A.java"), "").unwrap();
        assert!(has_files(&root, &["java"], 8));
        assert!(!has_files(&root, &["java"], 2));
        // What is built is not code someone writes.
        assert!(!has_files(&root, &["kt"], 8));
        std::fs::remove_dir_all(&root).ok();
    }
}
