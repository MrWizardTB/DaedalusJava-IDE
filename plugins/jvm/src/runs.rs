//! What can be run: a main class (through the project's build, or a single file with
//! the JDK's own launcher), the tests, and any Maven goal or Gradle task.

use std::path::Path;
use std::sync::Arc;

use daedalus_ui::platform::env::Env;
use daedalus_ui::platform::ext::{
    DebugLaunch, FieldKind, Launch, RunConfig, RunField, RunType, TestMark, TestPick, TestReport,
};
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
    fn fields(&self, _p: &Project) -> Vec<RunField> {
        jvm_fields()
    }
    fn launch(&self, c: &RunConfig, p: &Project, env: &Env) -> Result<Launch, String> {
        app(c, p, env, None)
    }
    fn debugs(&self) -> bool {
        true
    }
    fn debug(&self, c: &RunConfig, p: &Project, env: &Env) -> Option<Result<DebugLaunch, String>> {
        Some((|| {
            if build::tool(p) == Some(Tool::Sbt) {
                return Err(NOT_YET.into());
            }
            let (debugger, agent) = Jvm::listen(&p.root)?;
            Ok(DebugLaunch {
                launch: app(c, p, env, Some(&agent))?,
                debugger: Arc::new(debugger),
            })
        })())
    }
}

/// The fields Application and Tests add, as IntelliJ IDEA has them.
fn jvm_fields() -> Vec<RunField> {
    vec![
        RunField {
            key: "jdk",
            label: "JDK",
            hint: "The one of Settings › Languages & Frameworks › JVM".into(),
            kind: FieldKind::Choice(jdk_homes()),
        },
        RunField {
            key: "vm_options",
            label: "VM options",
            hint: "-Xmx512m -Dkey=value".into(),
            kind: FieldKind::Text,
        },
    ]
}

/// The JDKs found when the project opened; looked for now if none was yet.
fn jdk_homes() -> Vec<String> {
    let found = jdk::found();
    if !found.is_empty() {
        return found;
    }
    jdk::all(&Env::new("Java1.0"))
        .into_iter()
        .map(|j| j.home.to_string_lossy().into_owned())
        .collect()
}

/// The JDK a configuration names (its folder), else the one of Settings.
fn jdk_of(c: &RunConfig, env: &Env) -> Result<Option<jdk::Jdk>, String> {
    let own = c.option("jdk").trim();
    if own.is_empty() {
        return Ok(jdk::chosen(env));
    }
    jdk::Jdk::at(Path::new(own))
        .map(Some)
        .ok_or_else(|| format!("{own} is not a JDK: it has no bin/java and no release file."))
}

/// The build tool, run on the configuration's JDK.
fn tool_launch(p: &Project, env: &Env, tool: Tool, args: &[&str], jdk: Option<&jdk::Jdk>) -> Result<Launch, String> {
    let mut l = build::launch(p, env, tool, args)?;
    if let Some(j) = jdk {
        l.env.retain(|(k, _)| k != "JAVA_HOME");
        l.env.push(("JAVA_HOME".into(), j.home.to_string_lossy().into_owned()));
    }
    Ok(l)
}

/// A program, run (or debugged, with the agent) as the build starts it.
fn app(c: &RunConfig, p: &Project, env: &Env, agent: Option<&str>) -> Result<Launch, String> {
    let args = words(&c.args);
    let mut vm = words(c.option("vm_options"));
    vm.extend(agent.map(str::to_string));
    let jdk = jdk_of(c, env)?;
    let joined = line(&args);
    Ok(match build::tool(p) {
        Some(Tool::Maven) => {
            // In a JVM of its own, on the classpath Maven makes: VM options and the
            // debugger's agent reach the program and not Maven.
            let java = jdk
                .as_ref()
                .map_or_else(|| "java".into(), |j| j.java().to_string_lossy().into_owned());
            let mut line: Vec<String> = vm.clone();
            line.extend(["-classpath".into(), "%classpath".into(), c.target.clone()]);
            line.extend(args);
            let exec_args = self::line(&line);
            let mut l = tool_launch(p, env, Tool::Maven, &[], jdk.as_ref())?;
            l.args = vec![
                "-q".into(),
                "-B".into(),
                "compile".into(),
                "org.codehaus.mojo:exec-maven-plugin:3.6.3:exec".into(),
                format!("-Dexec.executable={java}"),
                format!("-Dexec.args={exec_args}"),
            ];
            l
        }
        Some(Tool::Gradle) => {
            let mut l = tool_launch(p, env, Tool::Gradle, &["-q", "--console=plain", "run"], jdk.as_ref())?;
            if !args.is_empty() {
                l.args.push(format!("--args={joined}"));
            }
            if !vm.is_empty() {
                gradle_jvm_args(&mut l, env, &vm, &[])?;
            }
            l
        }
        Some(Tool::Sbt) => {
            // runMain runs in sbt's own JVM: the options are given to it.
            let mut l = tool_launch(p, env, Tool::Sbt, &[], jdk.as_ref())?;
            l.args.extend(vm.iter().map(|o| format!("-J{o}")));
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
            let j = jdk.ok_or("No JDK was found: install one, or set JAVA_HOME.")?;
            let mut l = Launch::new(j.java(), &[]);
            l.args.extend(vm);
            l.args.push(c.target.clone());
            l.args.extend(args);
            l
        }
    })
}

#[cfg(test)]
mod launch_tests {
    use super::*;

    #[test]
    fn lines_keep_words_whole() {
        let w = words(r#"-Dtag="a b" plain 'say "hi"'"#);
        assert_eq!(words(&line(&w)), w);
        assert_eq!(quoted("-Xmx512m"), "-Xmx512m");
        assert_eq!(quoted("a b"), "\"a b\"");
        assert_eq!(quoted(r#"say "hi""#), r#"'say "hi"'"#);
        assert_eq!(quoted(""), "\"\"");
    }

    #[test]
    fn gradle_gets_each_option_as_its_own_string() {
        let s = gradle_script(&["-Xmx1g".into(), "-Dname=it's".into()], &[]);
        assert!(s.contains(r"jvmArgs(['-Xmx1g', '-Dname=it\'s'])"), "{s}");
        assert!(!s.contains("Test"));
        let t = gradle_script(&[], &["-ea".into()]);
        assert!(t.contains("tasks.withType(Test)") && t.contains("['-ea']"), "{t}");
    }
}

/// Words as one line that Maven's exec and Surefire, Gradle's `--args` and sbt split back
/// into the same words.
fn line(words: &[String]) -> String {
    words.iter().map(|w| quoted(w)).collect::<Vec<_>>().join(" ")
}

/// A word quoted when it holds a space or a quote.
fn quoted(w: &str) -> String {
    if !w.is_empty() && !w.contains([' ', '\t', '"', '\'']) {
        return w.to_string();
    }
    if w.contains('"') {
        format!("'{w}'")
    } else {
        format!("\"{w}\"")
    }
}

/// Said for what cannot be debugged yet.
const NOT_YET: &str =
    "Debugging works with Maven and Gradle projects and Java files run by themselves; sbt comes later.";

/// Gradle starts programs and tests in JVMs of their own: an init script gives those
/// (and only those) the options: `run` to JavaExec tasks, `test` to Test tasks.
fn gradle_jvm_args(l: &mut Launch, env: &Env, run: &[String], test: &[String]) -> Result<(), String> {
    let dir = env.cache.join("jvm-run");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let script = dir.join(format!("options-{}.gradle", fnv(&format!("{run:?}{test:?}"))));
    std::fs::write(&script, gradle_script(run, test)).map_err(|e| e.to_string())?;
    l.args.insert(0, script.to_string_lossy().into_owned());
    l.args.insert(0, "--init-script".into());
    Ok(())
}

/// The init script that gives Gradle's program and test JVMs these options.
pub fn gradle_script(run: &[String], test: &[String]) -> String {
    let list = |v: &[String]| {
        v.iter()
            .map(|a| format!("'{}'", a.replace('\\', "\\\\").replace('\'', "\\'")))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut out = String::from("allprojects {\n");
    if !run.is_empty() {
        out.push_str(&format!(
            "    tasks.withType(JavaExec).configureEach {{ jvmArgs([{}]) }}\n",
            list(run)
        ));
    }
    if !test.is_empty() {
        out.push_str(&format!(
            "    tasks.withType(Test).configureEach {{ jvmArgs([{}]); maxParallelForks = 1; outputs.upToDateWhen {{ false }} }}\n",
            list(test)
        ));
    }
    out.push_str("}\n");
    out
}

/// A short name for what a script holds, so that one is written per set of options.
fn fnv(s: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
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
    fn fields(&self, _p: &Project) -> Vec<RunField> {
        jvm_fields()
    }
    fn launch(&self, c: &RunConfig, p: &Project, env: &Env) -> Result<Launch, String> {
        tests(c, p, env, None)
    }
    fn tests(&self, _c: &RunConfig, _p: &Project) -> bool {
        true
    }
    fn debugs(&self) -> bool {
        true
    }
    fn debug(&self, c: &RunConfig, p: &Project, env: &Env) -> Option<Result<DebugLaunch, String>> {
        Some((|| {
            if !matches!(build::tool(p), Some(Tool::Maven | Tool::Gradle)) {
                return Err(NOT_YET.into());
            }
            let (debugger, agent) = Jvm::listen(&p.root)?;
            Ok(DebugLaunch {
                launch: tests(c, p, env, Some(&agent))?,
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

/// The tests, run (or debugged, with the agent) by the build in the JVMs it starts for them.
fn tests(c: &RunConfig, p: &Project, env: &Env, agent: Option<&str>) -> Result<Launch, String> {
    let tool = build::tool(p).ok_or("Tests run through the project's build: Maven, Gradle or sbt.")?;
    testing::clear_reports(&p.root, tool);
    let jdk = jdk_of(c, env)?;
    let vm = words(c.option("vm_options"));
    let mut l = tool_launch(p, env, tool, &[], jdk.as_ref())?;
    l.args = testing::args(tool, &c.target);
    match tool {
        Tool::Maven => {
            if !vm.is_empty() {
                l.args.push(format!("-DargLine={}", line(&vm)));
            }
            // Surefire starts the tests' JVM with this beside the options.
            if let Some(a) = agent {
                l.args.push(format!("-Dmaven.surefire.debug={a}"));
            }
        }
        Tool::Gradle => {
            let mut all = vm;
            all.extend(agent.map(str::to_string));
            if !all.is_empty() {
                gradle_jvm_args(&mut l, env, &[], &all)?;
            }
        }
        Tool::Sbt => {
            for (i, o) in vm.iter().enumerate() {
                l.args.insert(i, format!("-J{o}"));
            }
        }
    }
    l.args.extend(words(&c.args));
    Ok(l)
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
        // The configuration's folder and variables are the platform's to add.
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
