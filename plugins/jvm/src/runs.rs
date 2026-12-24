//! What can be run: a main class (through the project's build, or a single file with
//! the JDK's own launcher), the tests, and any Maven goal or Gradle task.

use std::path::Path;
use std::sync::Arc;

use daedalus_ui::platform::env::Env;
use daedalus_ui::platform::ext::{DebugLaunch, Launch, RunConfig, RunType, TestMark, TestPick, TestReport};
use daedalus_ui::platform::project::Project;

use crate::build::{self, Tool};
use crate::debug::Jvm;
use crate::{jdk, testing};

pub fn all() -> Vec<Arc<dyn RunType>> {
    vec![
        Arc::new(App),
        Arc::new(Tests),
        Arc::new(Goal(Tool::Maven)),
        Arc::new(Goal(Tool::Gradle)),
    ]
}

/// Words as a shell splits them, with '…' and "…" kept whole.
pub fn words(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut now = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;
    for c in s.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => now.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                started = true;
            }
            (None, c) if c.is_whitespace() => {
                if started || !now.is_empty() {
                    out.push(std::mem::take(&mut now));
                }
                started = false;
            }
            (None, c) => now.push(c),
        }
    }
    if started || !now.is_empty() {
        out.push(now);
    }
    out
}

fn config(name: &str, kind: &str, target: &str) -> RunConfig {
    RunConfig {
        name: name.into(),
        kind: kind.into(),
        target: target.into(),
        found: true,
        ..RunConfig::default()
    }
}

// ---- main classes ------------------------------------------------------------------------

/// A program's entry point in a file: the class the JVM starts.
pub fn main_class(file: &Path, text: &str) -> Option<String> {
    let ext = file.extension()?.to_str()?;
    let stem = file.file_stem()?.to_str()?;
    let pkg = testing::package(text);
    let qualify = |c: &str| {
        if pkg.is_empty() {
            c.to_string()
        } else {
            format!("{pkg}.{c}")
        }
    };
    match ext {
        "java" => {
            let classic = text.contains("static void main(");
            // Java 25's compact source files: `void main()` alone in the file.
            let compact = text.lines().any(|l| {
                let t = l.trim_start();
                (t.starts_with("void main(") || t.starts_with("public void main(")) && l.len() - t.len() <= 4
            });
            (classic || compact).then(|| qualify(stem))
        }
        "kt" => {
            // A main at the top of the file lives in a class named after the file.
            if text
                .lines()
                .any(|l| l.starts_with("fun main(") || l.starts_with("suspend fun main("))
            {
                let mut cls: String = stem.chars().take(1).flat_map(char::to_uppercase).collect();
                cls.push_str(&stem[stem.chars().next()?.len_utf8()..]);
                return Some(qualify(&format!("{cls}Kt")));
            }
            None
        }
        "scala" => {
            // `@main def hello() = …` is a class named `hello`.
            for l in text.lines() {
                if let Some(rest) = l.trim().strip_prefix("@main def ") {
                    let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
                    if !name.is_empty() {
                        return Some(qualify(&name));
                    }
                }
            }
            // `object Main { def main(args: Array[String]) … }` or `object Main extends App`.
            if text.contains("def main(") || text.contains("extends App") {
                for l in text.lines() {
                    if let Some(rest) = l.trim().strip_prefix("object ") {
                        let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
                        if !name.is_empty() {
                            return Some(qualify(&name));
                        }
                    }
                }
            }
            None
        }
        _ => None,
    }
}

/// Source files of the main code (not tests), no more than `limit`.
fn main_sources(root: &Path, limit: usize) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(list) = std::fs::read_dir(&d) else { continue };
        for e in list.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let p = e.path();
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                let skip = name.starts_with('.')
                    || matches!(
                        name.as_str(),
                        "target" | "build" | "out" | "node_modules" | "test" | "tests" | "testFixtures"
                    )
                    || name.ends_with("Test");
                if !skip {
                    stack.push(p);
                }
            } else if p.extension().is_some_and(|x| x == "java" || x == "kt" || x == "scala") {
                out.push(p);
                if out.len() >= limit {
                    return out;
                }
            }
        }
    }
    out
}

struct App;

impl App {
    fn found(p: &Project, file: &Path) -> Option<RunConfig> {
        let text = std::fs::read_to_string(file).ok()?;
        let class = main_class(file, &text)?;
        let name = class.rsplit('.').next().unwrap_or(&class);
        // Without a build, a Java file runs by itself; it is named by its path.
        let target = if build::tool(p).is_none() && file.extension().is_some_and(|x| x == "java") {
            p.relative(file).to_string_lossy().into_owned()
        } else {
            class.clone()
        };
        Some(config(name, "jvm-app", &target))
    }
}

impl RunType for App {
    fn id(&self) -> &'static str {
        "jvm-app"
    }
    fn name(&self) -> &'static str {
        "Application"
    }
    fn icon(&self) -> &'static str {
        "class"
    }
    fn target_label(&self) -> &'static str {
        "Main class"
    }
    fn detect(&self, p: &Project) -> Vec<RunConfig> {
        let mut out: Vec<RunConfig> = Vec::new();
        for f in main_sources(&p.root, 400) {
            if let Some(c) = Self::found(p, &f)
                && !out.iter().any(|o| o.target == c.target)
            {
                out.push(c);
            }
            if out.len() >= 12 {
                break;
            }
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    }
    fn for_file(&self, p: &Project, file: &Path) -> Option<RunConfig> {
        Self::found(p, file)
    }
    fn launch(&self, c: &RunConfig, p: &Project, env: &Env) -> Result<Launch, String> {
        let args = words(&c.args);
        let joined = args.join(" ");
        let mut l = match build::tool(p) {
            Some(Tool::Maven) => {
                let mut a = vec![
                    "-q".to_string(),
                    "-B".into(),
                    "compile".into(),
                    "org.codehaus.mojo:exec-maven-plugin:3.6.3:java".into(),
                    format!("-Dexec.mainClass={}", c.target),
                ];
                if !args.is_empty() {
                    a.push(format!("-Dexec.args={joined}"));
                }
                let mut l = build::launch(p, env, Tool::Maven, &[])?;
                l.args = a;
                l
            }
            Some(Tool::Gradle) => {
                let mut l = build::launch(p, env, Tool::Gradle, &["-q", "--console=plain", "run"])?;
                if !args.is_empty() {
                    l.args.push(format!("--args={joined}"));
                }
                l
            }
            Some(Tool::Sbt) => {
                let mut l = build::launch(p, env, Tool::Sbt, &[])?;
                l.args
                    .push(format!("runMain {} {joined}", c.target).trim_end().to_string());
                l
            }
            None => {
                if !c.target.ends_with(".java") {
                    return Err(
                        "Without Maven, Gradle or sbt, only a Java file runs by itself. Add a build to run Kotlin or Scala."
                            .into(),
                    );
                }
                let j = jdk::chosen(env).ok_or("No JDK was found: install one, or set JAVA_HOME.")?;
                let mut l = Launch::new(j.java(), &[&c.target]);
                l.args.extend(args);
                l
            }
        };
        if !c.dir.is_empty() {
            l.dir = p.root.join(&c.dir);
        }
        l.env.extend(c.env.iter().cloned());
        Ok(l)
    }
    fn debugs(&self) -> bool {
        true
    }
    fn debug(&self, c: &RunConfig, p: &Project, env: &Env) -> Option<Result<DebugLaunch, String>> {
        Some((|| {
            let mut l = self.launch(c, p, env)?;
            let (debugger, agent) = Jvm::listen(&p.root)?;
            match build::tool(p) {
                // exec:java runs the program in Maven's own JVM.
                Some(Tool::Maven) => with_maven_opts(&mut l, &agent),
                Some(Tool::Gradle) => with_gradle_agent(&mut l, env, &agent)?,
                Some(Tool::Sbt) => return Err(NOT_YET.into()),
                None => l.args.insert(0, agent),
            }
            Ok(DebugLaunch {
                launch: l,
                debugger: Arc::new(debugger),
            })
        })())
    }
}

/// Said for what cannot be debugged yet.
const NOT_YET: &str =
    "Debugging works with Maven and Gradle projects and Java files run by themselves; sbt comes later.";

/// Gradle starts programs and tests in JVMs of their own: an init script gives those
/// (and only those) the agent.
fn with_gradle_agent(l: &mut Launch, env: &Env, agent: &str) -> Result<(), String> {
    let dir = env.cache.join("jvm-debug");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let port = agent.rsplit(':').next().unwrap_or("0");
    let script = dir.join(format!("debug-{port}.gradle"));
    let text = format!(
        "allprojects {{\n    tasks.withType(JavaExec).configureEach {{ jvmArgs '{agent}' }}\n    tasks.withType(Test).configureEach {{ jvmArgs '{agent}'; maxParallelForks = 1; outputs.upToDateWhen {{ false }} }}\n}}\n"
    );
    std::fs::write(&script, text).map_err(|e| e.to_string())?;
    l.args.insert(0, script.to_string_lossy().into_owned());
    l.args.insert(0, "--init-script".into());
    Ok(())
}

/// The agent in MAVEN_OPTS, after what the person set there.
fn with_maven_opts(l: &mut Launch, agent: &str) {
    let own = l
        .env
        .iter()
        .rev()
        .find(|(k, _)| k == "MAVEN_OPTS")
        .map(|(_, v)| v.clone())
        .or_else(|| std::env::var("MAVEN_OPTS").ok())
        .unwrap_or_default();
    l.env.retain(|(k, _)| k != "MAVEN_OPTS");
    l.env
        .push(("MAVEN_OPTS".into(), format!("{own} {agent}").trim().to_string()));
}

// ---- tests -------------------------------------------------------------------------------

struct Tests;

fn has_tests(p: &Project) -> bool {
    p.has("src/test") || p.has("test")
}

impl RunType for Tests {
    fn id(&self) -> &'static str {
        "jvm-tests"
    }
    fn name(&self) -> &'static str {
        "Tests"
    }
    fn icon(&self) -> &'static str {
        "tests"
    }
    fn target_label(&self) -> &'static str {
        "Tests (empty for all)"
    }
    fn detect(&self, p: &Project) -> Vec<RunConfig> {
        if build::tool(p).is_some() && has_tests(p) {
            vec![config("All Tests", "jvm-tests", "")]
        } else {
            Vec::new()
        }
    }
    fn for_file(&self, p: &Project, file: &Path) -> Option<RunConfig> {
        let tool = build::tool(p)?;
        let text = std::fs::read_to_string(file).ok()?;
        let m = testing::marks(file, &text).into_iter().find(|m| m.group)?;
        let pick = TestPick {
            file: file.to_path_buf(),
            groups: m.groups.clone(),
            name: m.name.clone(),
            line: Some(m.line),
            group: true,
        };
        Some(config(&m.name, "jvm-tests", &testing::filter(p, tool, &[pick])?))
    }
    fn launch(&self, c: &RunConfig, p: &Project, env: &Env) -> Result<Launch, String> {
        let tool = build::tool(p).ok_or("Tests run through the project's build: Maven, Gradle or sbt.")?;
        testing::clear_reports(&p.root, tool);
        let mut l = build::launch(p, env, tool, &[])?;
        l.args = testing::args(tool, &c.target);
        l.args.extend(words(&c.args));
        if !c.dir.is_empty() {
            l.dir = p.root.join(&c.dir);
        }
        l.env.extend(c.env.iter().cloned());
        Ok(l)
    }
    fn tests(&self, _c: &RunConfig, _p: &Project) -> bool {
        true
    }
    fn debugs(&self) -> bool {
        true
    }
    fn debug(&self, c: &RunConfig, p: &Project, env: &Env) -> Option<Result<DebugLaunch, String>> {
        Some((|| {
            let tool = build::tool(p);
            if !matches!(tool, Some(Tool::Maven | Tool::Gradle)) {
                return Err(NOT_YET.into());
            }
            let mut l = self.launch(c, p, env)?;
            let (debugger, agent) = Jvm::listen(&p.root)?;
            if tool == Some(Tool::Gradle) {
                with_gradle_agent(&mut l, env, &agent)?;
            } else {
                // Surefire starts the tests' JVM with this instead of its own debug option.
                l.args.push(format!("-Dmaven.surefire.debug={agent}"));
            }
            Ok(DebugLaunch {
                launch: l,
                debugger: Arc::new(debugger),
            })
        })())
    }
    fn report(&self, _c: &RunConfig, p: &Project, _env: &Env) -> Option<Result<TestReport, String>> {
        testing::read(&p.root, build::tool(p)?)
    }
    fn tests_in(&self, p: &Project, file: &Path, text: &str) -> Vec<TestMark> {
        if build::tool(p).is_none() {
            return Vec::new();
        }
        testing::marks(file, text)
    }
    fn only(&self, c: &RunConfig, p: &Project, picks: &[TestPick]) -> Option<RunConfig> {
        let tool = build::tool(p)?;
        let filter = testing::filter(p, tool, picks)?;
        let name = match picks {
            [one] => [one.groups.clone(), vec![one.name.clone()]].concat().join("."),
            _ => format!("{} tests", picks.len()),
        };
        Some(RunConfig {
            name,
            target: filter,
            found: false,
            ..c.clone()
        })
    }
}

// ---- goals and tasks ---------------------------------------------------------------------

/// Any Maven goal or Gradle task, as written on the command line.
struct Goal(Tool);

impl RunType for Goal {
    fn id(&self) -> &'static str {
        match self.0 {
            Tool::Gradle => "gradle",
            _ => "maven",
        }
    }
    fn name(&self) -> &'static str {
        match self.0 {
            Tool::Gradle => "Gradle",
            _ => "Maven",
        }
    }
    fn icon(&self) -> &'static str {
        match self.0 {
            Tool::Gradle => "gradle",
            _ => "maven",
        }
    }
    fn target_label(&self) -> &'static str {
        match self.0 {
            Tool::Gradle => "Tasks",
            _ => "Goals",
        }
    }
    fn launch(&self, c: &RunConfig, p: &Project, env: &Env) -> Result<Launch, String> {
        let mut l = build::launch(p, env, self.0, &[])?;
        if self.0 == Tool::Maven {
            l.args.push("-B".into());
        } else {
            l.args.push("--console=plain".into());
        }
        l.args.extend(words(&c.target));
        l.args.extend(words(&c.args));
        if !c.dir.is_empty() {
            l.dir = p.root.join(&c.dir);
        }
        l.env.extend(c.env.iter().cloned());
        Ok(l)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn main_classes_are_found_in_each_language() {
        let j = Path::new("Cart.java");
        assert_eq!(
            main_class(
                j,
                "package shop;\nclass Cart { public static void main(String[] a) {} }"
            ),
            Some("shop.Cart".into())
        );
        assert_eq!(
            main_class(j, "void main() {\n    IO.println(1);\n}\n"),
            Some("Cart".into())
        );
        assert_eq!(main_class(j, "class Cart { void total() {} }"), None);
        let k = Path::new("receipt.kt");
        assert_eq!(
            main_class(k, "package shop\n\nfun main() {}\n"),
            Some("shop.ReceiptKt".into())
        );
        assert_eq!(main_class(k, "class A {\n    fun main() {}\n}\n"), None);
        let s = Path::new("Main.scala");
        assert_eq!(
            main_class(s, "package a\n@main def hello(): Unit = ()\n"),
            Some("a.hello".into())
        );
        assert_eq!(
            main_class(s, "object Main {\n  def main(args: Array[String]): Unit = ()\n}\n"),
            Some("Main".into())
        );
    }

    #[test]
    fn words_keep_quoted_text_whole() {
        assert_eq!(words(r#"clean "a b" 'c d' e"#), ["clean", "a b", "c d", "e"]);
        assert_eq!(words(r#"-Dx="" y"#), ["-Dx=", "y"]);
        assert!(words("  ").is_empty());
    }
}
