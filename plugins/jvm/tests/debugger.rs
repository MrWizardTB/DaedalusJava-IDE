//! The debugger, end to end: a real JVM connects to the plugin's debugger, stops at
//! breakpoints, shows variables, works out expressions, steps and runs to the end.
//!
//! Needs `java` (11 or newer). With DAEDALUS_DEBUG_PROJECTS naming a folder holding the
//! three New Project templates, built once (`daedalus-java-maven`, `daedalus-kotlin-maven`,
//! `daedalus-scala-maven`), it debugs them through Maven too: each app, and a JUnit test.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use daedalus_plugin_jvm::debug::Jvm;
use daedalus_ui::platform::ext::{Breakpoint, DebugCommand, DebugEvent, Debugger, Frame, Step, Value};

struct Run {
    events: Receiver<DebugEvent>,
    commands: Sender<DebugCommand>,
    printed: Receiver<String>,
    child: Child,
}

/// Starts the program `command` makes from the agent option, under the debugger.
fn start(root: &Path, breakpoints: Vec<Breakpoint>, command: impl FnOnce(&str) -> Command) -> Run {
    let (jvm, agent) = Jvm::listen(root).expect("listens");
    let mut child = command(&agent)
        .current_dir(root)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("starts");
    let (lines, output) = channel();
    let (printed_tx, printed) = channel();
    let out = BufReader::new(child.stdout.take().unwrap());
    std::thread::spawn(move || {
        for l in out.lines().map_while(Result::ok) {
            printed_tx.send(l.clone()).ok();
            lines.send(l).ok();
        }
    });
    let (commands, asked) = channel();
    let (tx, events) = channel();
    std::thread::spawn(move || {
        jvm.run(
            breakpoints,
            output,
            asked,
            Box::new(move |e| {
                tx.send(e).ok();
            }),
        );
    });
    Run {
        events,
        commands,
        printed,
        child,
    }
}

impl Run {
    fn next(&self, limit: u64) -> DebugEvent {
        match self.events.recv_timeout(Duration::from_secs(limit)) {
            Ok(DebugEvent::Failed(e)) => panic!("the debugger failed: {e}"),
            Ok(e) => e,
            Err(_) => panic!("nothing came in {limit} s"),
        }
    }

    /// The next pause, past Ready and Resumed.
    fn paused(&self, limit: u64) -> (String, Vec<Frame>) {
        let until = Instant::now() + Duration::from_secs(limit);
        loop {
            let left = until.saturating_duration_since(Instant::now()).as_secs().max(1);
            match self.next(left) {
                DebugEvent::Paused { reason, frames } => return (reason, frames),
                DebugEvent::Ended => panic!("it ended without stopping"),
                _ => {}
            }
        }
    }

    fn send(&self, c: DebugCommand) {
        self.commands.send(c).unwrap();
    }

    fn children(&self, reference: &str) -> Vec<Value> {
        self.send(DebugCommand::Expand(reference.into()));
        loop {
            if let DebugEvent::Children { reference: r, values } = self.next(30)
                && r == reference
            {
                return values;
            }
        }
    }

    fn evaluate(&self, frame: usize, text: &str) -> Result<Value, String> {
        self.send(DebugCommand::Evaluate {
            frame,
            text: text.into(),
        });
        loop {
            if let DebugEvent::Evaluated { text: t, result } = self.next(30)
                && t == text
            {
                return result;
            }
        }
    }

    fn ends(mut self, limit: u64) -> Vec<String> {
        let until = Instant::now() + Duration::from_secs(limit);
        loop {
            let left = until.saturating_duration_since(Instant::now()).as_secs().max(1);
            match self.next(left) {
                DebugEvent::Ended => break,
                DebugEvent::Paused { frames, .. } => {
                    panic!("it stopped again at {:?}", frames.first().map(|f| (&f.name, f.line)))
                }
                _ => {}
            }
        }
        self.child.wait().ok();
        self.printed.try_iter().collect()
    }
}

fn java_here() -> bool {
    Command::new("java")
        .arg("-version")
        .output()
        .is_ok_and(|o| o.status.success())
}

fn at(file: &Path, line: usize, condition: &str) -> Breakpoint {
    Breakpoint {
        file: file.to_path_buf(),
        line,
        condition: condition.into(),
    }
}

fn value<'a>(values: &'a [Value], name: &str) -> &'a Value {
    values
        .iter()
        .find(|v| v.name == name)
        .unwrap_or_else(|| panic!("no {name} in {values:?}"))
}

const SHOP: &str = r#"public class Shop {
    static int total(int[] prices) {
        int sum = 0;
        for (int p : prices) {
            sum += p;
        }
        return sum;
    }

    public static void main(String[] args) {
        String who = "shop";
        int t = total(new int[] {300, 600});
        System.out.println(who + " " + t);
    }
}
"#;

fn shop() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("daedalus-jdwp-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("Shop.java"), SHOP).unwrap();
    dir.canonicalize().unwrap()
}

fn java_file(agent: &str) -> Command {
    let mut c = Command::new("java");
    c.args([agent, "Shop.java"]);
    c
}

#[test]
fn it_stops_shows_values_and_steps_in_a_java_file() {
    if !java_here() {
        eprintln!("java is not installed; not tested");
        return;
    }
    let dir = shop();
    let file = dir.join("Shop.java");
    let run = start(&dir, vec![at(&file, 6, "")], java_file);
    let (reason, frames) = run.paused(120);
    assert_eq!(reason, "Breakpoint");
    assert_eq!(frames[0].name, "Shop.total");
    assert_eq!((frames[0].file.as_deref(), frames[0].line), (Some(file.as_path()), 6));
    assert_eq!((frames[1].name.as_str(), frames[1].line), ("Shop.main", 11));
    let locals = run.children(frames[0].scopes[0].reference.as_deref().unwrap());
    assert_eq!(value(&locals, "sum").text, "900");
    let prices = value(&locals, "prices");
    assert_eq!(prices.text, "int[2]");
    let items = run.children(prices.reference.as_deref().unwrap());
    assert_eq!((items[0].name.as_str(), items[0].text.as_str()), ("[0]", "300"));
    assert_eq!(run.evaluate(0, "sum == 900").unwrap().text, "true");
    assert_eq!(run.evaluate(0, "prices.length").unwrap().text, "2");
    assert!(run.evaluate(0, "sum + 1").is_err(), "sums are not worked out");
    // The caller's variables, by its frame.
    let theirs = run.children(frames[1].scopes[0].reference.as_deref().unwrap());
    assert_eq!(value(&theirs, "who").text, "\"shop\"");
    run.send(DebugCommand::Step(Step::Over));
    let (reason, frames) = run.paused(60);
    assert_eq!(reason, "Step");
    assert_eq!(frames[0].name, "Shop.main");
    run.send(DebugCommand::Resume);
    let printed = run.ends(60);
    assert!(printed.iter().any(|l| l == "shop 900"), "{printed:?}");
}

#[test]
fn a_condition_stops_only_when_it_holds() {
    if !java_here() {
        eprintln!("java is not installed; not tested");
        return;
    }
    let dir = shop();
    let file = dir.join("Shop.java");
    let run = start(&dir, vec![at(&file, 4, "p > 400")], java_file);
    let (_, frames) = run.paused(120);
    assert_eq!(frames[0].line, 4);
    assert_eq!(run.evaluate(0, "p").unwrap().text, "600");
    // Taking the breakpoints away lets it run to the end.
    run.send(DebugCommand::Breakpoints(Vec::new()));
    run.send(DebugCommand::Resume);
    let printed = run.ends(60);
    assert!(printed.iter().any(|l| l == "shop 900"), "{printed:?}");
}

/// The line (from 0) of the first that holds `text`.
fn line_of(file: &Path, text: &str) -> usize {
    std::fs::read_to_string(file)
        .unwrap()
        .lines()
        .position(|l| l.contains(text))
        .unwrap_or_else(|| panic!("{text} not in {}", file.display()))
}

fn maven(root: &Path, args: &[&str]) -> Command {
    let mut c = Command::new("mvn");
    c.args(["-q", "-B"]).args(args).current_dir(root);
    let repo = std::env::var("HOME")
        .map(|h| format!("-Dmaven.repo.local={h}/.m2/repository"))
        .unwrap_or_default();
    c.env("MAVEN_OPTS", repo);
    c
}

#[test]
fn it_debugs_the_templates_through_maven() {
    let Some(folder) = std::env::var_os("DAEDALUS_DEBUG_PROJECTS") else {
        eprintln!("DAEDALUS_DEBUG_PROJECTS is not set; not tested");
        return;
    };
    let folder = PathBuf::from(folder).canonicalize().unwrap();
    let only = std::env::var("DAEDALUS_DEBUG_ONLY").unwrap_or_default();
    for (project, source, class, function) in [
        (
            "daedalus-java-maven",
            "src/main/java/org/example/Main.java",
            "org.example.Main",
            "Main.greet",
        ),
        (
            "daedalus-kotlin-maven",
            "src/main/kotlin/org/example/Main.kt",
            "org.example.MainKt",
            "MainKt.greet",
        ),
        (
            "daedalus-scala-maven",
            "src/main/scala/org/example/Main.scala",
            "org.example.Main",
            "Main$.greet",
        ),
    ] {
        if !project.contains(&only) {
            continue;
        }
        let root = folder.join(project);
        let file = root.join(source);
        let line = line_of(&file, "Hello, ");
        // As the Application configuration starts it: a JVM of its own, by exec:exec.
        let run = start(&root, vec![at(&file, line, "")], |agent| {
            let args = format!("-Dexec.args={agent} -classpath %classpath {class}");
            maven(
                &root,
                &[
                    "compile",
                    "org.codehaus.mojo:exec-maven-plugin:3.6.3:exec",
                    "-Dexec.executable=java",
                    &args,
                ],
            )
        });
        let (reason, frames) = run.paused(600);
        assert_eq!(reason, "Breakpoint", "{project}");
        assert_eq!(frames[0].name, function, "{project}");
        assert_eq!(
            (frames[0].file.as_deref(), frames[0].line),
            (Some(file.as_path()), line),
            "{project}"
        );
        assert_eq!(run.evaluate(0, "name").unwrap().text, "\"world\"", "{project}");
        run.send(DebugCommand::Resume);
        let printed = run.ends(120);
        assert!(printed.iter().any(|l| l == "Hello, world!"), "{project}: {printed:?}");
    }
    // A test, in the JVM Surefire starts for the tests.
    let root = folder.join("daedalus-java-maven");
    let test = root.join("src/test/java/org/example/MainTest.java");
    let line = line_of(&test, "assertEquals(\"");
    let run = start(&root, vec![at(&test, line, "")], |agent| {
        let debug = format!("-Dmaven.surefire.debug={agent}");
        maven(&root, &["test", &debug])
    });
    let (_, frames) = run.paused(600);
    assert_eq!(frames[0].name, "MainTest.greetsByName");
    assert_eq!(frames[0].file.as_deref(), Some(test.as_path()));
    run.send(DebugCommand::Resume);
    run.ends(120);
}

/// With DAEDALUS_DEBUG_GRADLE naming a Gradle project whose `MainTest.java` calls
/// `assertEquals(`, a test is debugged the way the IDE does it: an init script.
#[test]
fn it_debugs_a_gradle_test() {
    let Some(root) = std::env::var_os("DAEDALUS_DEBUG_GRADLE") else {
        eprintln!("DAEDALUS_DEBUG_GRADLE is not set; not tested");
        return;
    };
    let root = PathBuf::from(root).canonicalize().unwrap();
    let test = root.join("src/test/java/org/example/MainTest.java");
    let line = line_of(&test, "assertEquals(\"");
    let script = std::env::temp_dir().join(format!("daedalus-gradle-debug-{}.gradle", std::process::id()));
    let run = start(&root, vec![at(&test, line, "")], |agent| {
        std::fs::write(
            &script,
            format!(
                "allprojects {{\n    tasks.withType(Test).configureEach {{ jvmArgs '{agent}'; maxParallelForks = 1; outputs.upToDateWhen {{ false }} }}\n}}\n"
            ),
        )
        .unwrap();
        let mut c = Command::new("gradle");
        c.args([
            "--init-script",
            &script.to_string_lossy(),
            "test",
            "--console=plain",
            "--tests",
            "MainTest",
        ]);
        c
    });
    let (_, frames) = run.paused(300);
    assert_eq!(frames[0].name, "MainTest.greetsByName");
    run.send(DebugCommand::Resume);
    run.ends(120);
}
