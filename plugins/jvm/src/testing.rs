//! JUnit tests (and those of any tool that writes JUnit's XML reports): found in the
//! code for the marks beside them, run by the project's build, and read back from the
//! reports the build writes.
//!
//! Maven's Surefire, Gradle and sbt all write `TEST-*.xml`, one file per class, with
//! nested classes named `Outer$Inner`.

use std::path::{Path, PathBuf};

use daedalus_ui::platform::ext::{Outcome, TestCase, TestMark, TestPick, TestReport};
use daedalus_ui::platform::project::Project;
use tree_sitter::{Node, Parser};

use crate::build::Tool;

/// Where each build writes its reports, under each module's folder.
pub fn report_dirs(tool: Tool) -> &'static [&'static str] {
    match tool {
        Tool::Maven => &["target/surefire-reports", "target/failsafe-reports"],
        Tool::Gradle => &["build/test-results"],
        Tool::Sbt => &["target/test-reports"],
    }
}

/// Every report folder of the project and its modules (no deeper than three folders).
pub fn report_folders(root: &Path, tool: Tool) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut modules = vec![root.to_path_buf()];
    let mut at = 0;
    while at < modules.len() {
        let m = modules[at].clone();
        at += 1;
        for d in report_dirs(tool) {
            let p = m.join(d);
            if p.is_dir() {
                out.push(p);
            }
        }
        let depth = m.strip_prefix(root).map_or(0, |r| r.components().count());
        if depth >= 3 {
            continue;
        }
        let Ok(list) = std::fs::read_dir(&m) else { continue };
        for e in list.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if e.file_type().is_ok_and(|t| t.is_dir())
                && !name.starts_with('.')
                && !matches!(name.as_str(), "target" | "build" | "src" | "node_modules" | "out")
            {
                modules.push(e.path());
            }
        }
    }
    out
}

/// Reports of an earlier run are taken away first, so what is read is this run's.
pub fn clear_reports(root: &Path, tool: Tool) {
    for dir in report_folders(root, tool) {
        for f in xml_files(&dir) {
            std::fs::remove_file(f).ok();
        }
    }
}

fn xml_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(list) = std::fs::read_dir(dir) else { return out };
    for e in list.flatten() {
        let p = e.path();
        if p.is_dir() {
            // Gradle keeps one folder per test task (test, integrationTest…).
            out.extend(xml_files(&p));
        } else if p.extension().is_some_and(|x| x == "xml")
            && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("TEST-"))
        {
            out.push(p);
        }
    }
    out
}

/// One `<testcase>` of a report.
#[derive(Clone, Debug, PartialEq)]
pub struct Case {
    /// `shop.CartTest$Discounts`
    pub class: String,
    pub name: String,
    pub outcome: Outcome,
    pub millis: Option<f64>,
    pub message: String,
    pub trace: String,
}

/// The test cases of one report file.
pub fn parse(xml: &str) -> Result<Vec<Case>, String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for t in doc.descendants().filter(|n| n.has_tag_name("testcase")) {
        let class = t.attribute("classname").unwrap_or_default().to_string();
        let name = t.attribute("name").unwrap_or_default();
        // JUnit 5 under some tools writes the method with its brackets: `total()`.
        let name = name.strip_suffix("()").unwrap_or(name).to_string();
        let millis = t
            .attribute("time")
            .and_then(|s| s.replace(',', "").parse::<f64>().ok())
            .map(|s| s * 1000.0);
        let mut outcome = Outcome::Passed;
        let (mut message, mut trace) = (String::new(), String::new());
        for c in t.children().filter(roxmltree::Node::is_element) {
            match c.tag_name().name() {
                "failure" | "error" => {
                    outcome = Outcome::Failed;
                    message = c.attribute("message").unwrap_or_default().to_string();
                    trace = c.text().unwrap_or_default().trim().to_string();
                    if message.is_empty() {
                        message = trace.lines().next().unwrap_or_default().to_string();
                    }
                }
                "skipped" => {
                    outcome = Outcome::Skipped;
                    message = c.attribute("message").unwrap_or_default().to_string();
                }
                _ => {}
            }
        }
        out.push(Case {
            class,
            name,
            outcome,
            millis,
            message,
            trace,
        });
    }
    Ok(out)
}

/// The source file of a class, in the project's test folders (or anywhere in `src`).
/// A source file by its package folder (`org/example`) and name, as a class file
/// records them.
pub fn source_in(root: &Path, package: &str, file: &str) -> Option<PathBuf> {
    let mut folders = Vec::new();
    collect_source_roots(root, 0, &mut folders);
    folders.iter().map(|f| f.join(package).join(file)).find(|p| p.is_file())
}

pub fn source_of(root: &Path, class: &str) -> Option<PathBuf> {
    let outer = class.split('$').next()?;
    let relative = outer.replace('.', "/");
    let mut folders = Vec::new();
    collect_source_roots(root, 0, &mut folders);
    for f in &folders {
        for ext in ["java", "kt", "scala", "groovy"] {
            let p = f.join(format!("{relative}.{ext}"));
            if p.is_file() {
                return Some(p);
            }
        }
    }
    // Kotlin and Scala do not need the file named after the class.
    let simple = outer.rsplit('.').next()?;
    let package = outer.rsplit_once('.').map_or("", |(p, _)| p).replace('.', "/");
    for f in &folders {
        let dir = f.join(&package);
        let Ok(list) = std::fs::read_dir(&dir) else { continue };
        for e in list.flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "kt" || x == "scala")
                && std::fs::read_to_string(&p).is_ok_and(|t| declares(&t, simple))
            {
                return Some(p);
            }
        }
    }
    None
}

fn declares(text: &str, class: &str) -> bool {
    ["class ", "object "].iter().any(|k| {
        text.match_indices(k).any(|(i, _)| {
            let rest = &text[i + k.len()..];
            rest.starts_with(class) && !rest[class.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_')
        })
    })
}

/// `src/test/java`, `src/main/kotlin`… of the project and its modules.
fn collect_source_roots(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let src = dir.join("src");
    if src.is_dir() {
        let mut sets: Vec<PathBuf> = std::fs::read_dir(&src)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        // Tests first: a report is about them.
        sets.sort_by_key(|p| !p.file_name().is_some_and(|n| n.to_string_lossy().contains("test")));
        for set in sets {
            for lang in ["java", "kotlin", "scala", "groovy"] {
                let p = set.join(lang);
                if p.is_dir() {
                    out.push(p);
                }
            }
        }
        // sbt and Gradle also allow code straight in src/test/scala and the like; a
        // plain `src` holds code too.
        out.push(src);
    }
    if depth >= 3 {
        return;
    }
    let Ok(list) = std::fs::read_dir(dir) else { return };
    for e in list.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if e.file_type().is_ok_and(|t| t.is_dir())
            && !name.starts_with('.')
            && !matches!(name.as_str(), "src" | "target" | "build" | "out" | "node_modules")
        {
            collect_source_roots(&e.path(), depth + 1, out);
        }
    }
}

/// `at shop.CartTest$Discounts.tenPercentOff(CartTest.java:29)`: the first line of the
/// trace that is in the project.
fn failed_at(root: &Path, trace: &str) -> Option<(PathBuf, usize)> {
    for l in trace.lines() {
        let Some(at) = l.trim().strip_prefix("at ") else {
            continue;
        };
        let Some((call, place)) = at.split_once('(') else {
            continue;
        };
        let Some((file, line)) = place.trim_end_matches(')').rsplit_once(':') else {
            continue;
        };
        let Ok(line) = line.parse::<usize>() else { continue };
        // The class is the call without its method.
        let Some((class, _)) = call.rsplit_once('.') else {
            continue;
        };
        let Some(src) = source_of(root, class) else { continue };
        if src.file_name().is_some_and(|n| n.to_string_lossy() == file) {
            return Some((src, line.saturating_sub(1)));
        }
    }
    None
}

/// `shop.CartTest$Discounts` → `["CartTest", "Discounts"]`.
pub fn groups_of(class: &str) -> Vec<String> {
    let simple = class.rsplit('.').next().unwrap_or(class);
    simple.split('$').map(str::to_string).collect()
}

/// Everything the reports of a finished run say.
pub fn read(root: &Path, tool: Tool) -> Option<Result<TestReport, String>> {
    let files: Vec<PathBuf> = report_folders(root, tool).iter().flat_map(|d| xml_files(d)).collect();
    if files.is_empty() {
        return None;
    }
    let mut r = TestReport::default();
    for f in files {
        let text = match std::fs::read_to_string(&f) {
            Ok(t) => t,
            Err(e) => {
                r.errors.push((Some(f.clone()), e.to_string()));
                continue;
            }
        };
        let cases = match parse(&text) {
            Ok(c) => c,
            Err(e) => {
                r.errors
                    .push((Some(f.clone()), format!("The report could not be read: {e}")));
                continue;
            }
        };
        for c in cases {
            let file = source_of(root, &c.class).unwrap_or_else(|| f.clone());
            let failed = if c.outcome == Outcome::Failed {
                failed_at(root, &c.trace)
            } else {
                None
            };
            let message = if c.trace.is_empty() { c.message } else { tidy(&c.trace) };
            r.cases.push(TestCase {
                file,
                groups: groups_of(&c.class),
                name: c.name,
                project: String::new(),
                line: None,
                outcome: c.outcome,
                millis: c.millis,
                message,
                failed_at: failed,
            });
        }
    }
    Some(Ok(r))
}

/// The trace without the frames of JUnit, the build and the JDK's reflection.
fn tidy(trace: &str) -> String {
    let noise = [
        "at org.junit.",
        "at org.apache.maven.",
        "at org.gradle.",
        "at sbt.",
        "at java.base/jdk.internal.",
        "at java.base/java.lang.reflect.",
        "at java.base/java.util.",
        "at worker.org.gradle.",
        "at jdk.proxy",
    ];
    let mut out: Vec<&str> = Vec::new();
    for l in trace.lines() {
        let t = l.trim();
        if noise.iter().any(|n| t.starts_with(n)) {
            if out.last() != Some(&"\t…") {
                out.push("\t…");
            }
        } else {
            out.push(l);
        }
    }
    out.join("\n")
}

// ---- the tests written in a file -----------------------------------------------------

/// Annotations that make a method a test.
const TEST_ANNOTATIONS: &[&str] = &[
    "Test",
    "ParameterizedTest",
    "RepeatedTest",
    "TestFactory",
    "TestTemplate",
];

/// The tests a Java or Kotlin file holds, and the classes they are in.
pub fn marks(file: &Path, text: &str) -> Vec<TestMark> {
    let ext = file.extension().and_then(|e| e.to_str()).unwrap_or_default();
    let language: tree_sitter::Language = match ext {
        "java" => tree_sitter_java::LANGUAGE.into(),
        "kt" => tree_sitter_kotlin_ng::LANGUAGE.into(),
        _ => return Vec::new(),
    };
    let mut parser = Parser::new();
    if parser.set_language(&language).is_err() {
        return Vec::new();
    }
    let Some(tree) = parser.parse(text, None) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    walk(tree.root_node(), text, &mut Vec::new(), &mut out);
    // A class is marked only when it holds tests.
    let mut kept: Vec<TestMark> = Vec::new();
    for m in &out {
        if !m.group {
            kept.push(m.clone());
            continue;
        }
        let mut path = m.groups.clone();
        path.push(m.name.clone());
        if out.iter().any(|t| !t.group && t.groups.starts_with(&path)) {
            kept.push(m.clone());
        }
    }
    kept.sort_by_key(|m| m.line);
    kept
}

fn walk(n: Node, text: &str, groups: &mut Vec<String>, out: &mut Vec<TestMark>) {
    match n.kind() {
        "class_declaration" | "object_declaration" => {
            let name = n
                .child_by_field_name("name")
                .and_then(|x| x.utf8_text(text.as_bytes()).ok())
                .unwrap_or_default()
                .to_string();
            // Inner classes of JUnit 5 run only when they are @Nested.
            let counts = groups.is_empty() || annotations(n, text).iter().any(|a| a == "Nested");
            if !name.is_empty() && counts {
                out.push(TestMark {
                    line: name_line(n),
                    groups: groups.clone(),
                    name: name.clone(),
                    group: true,
                    filled: false,
                });
                groups.push(name);
                for c in n.children(&mut n.walk()) {
                    walk(c, text, groups, out);
                }
                groups.pop();
            }
            return;
        }
        "method_declaration" | "function_declaration" => {
            if !groups.is_empty()
                && annotations(n, text)
                    .iter()
                    .any(|a| TEST_ANNOTATIONS.contains(&a.as_str()))
            {
                let name = n
                    .child_by_field_name("name")
                    .and_then(|x| x.utf8_text(text.as_bytes()).ok())
                    .unwrap_or_default();
                // Kotlin allows `fun \`adds every item\`()`: the report names it without them.
                let name = name.trim_matches('`').to_string();
                out.push(TestMark {
                    line: name_line(n),
                    groups: groups.clone(),
                    name,
                    group: false,
                    filled: false,
                });
            }
            return;
        }
        _ => {}
    }
    for c in n.children(&mut n.walk()) {
        walk(c, text, groups, out);
    }
}

/// The line of a declaration's name, not of the annotations above it.
fn name_line(n: Node) -> usize {
    n.child_by_field_name("name")
        .map_or(n.start_position().row, |x| x.start_position().row)
}

/// The simple names of a declaration's annotations: `@org.junit.jupiter.api.Test` is `Test`.
fn annotations(n: Node, text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for c in n.children(&mut n.walk()) {
        if c.kind() != "modifiers" {
            continue;
        }
        for a in c.children(&mut c.walk()) {
            if !matches!(a.kind(), "annotation" | "marker_annotation") {
                continue;
            }
            let t = a.utf8_text(text.as_bytes()).unwrap_or_default();
            let t = t.trim_start_matches('@');
            let name = t.split(['(', ' ', '\n']).next().unwrap_or_default();
            out.push(name.rsplit('.').next().unwrap_or_default().to_string());
        }
    }
    out
}

/// The package a Java or Kotlin file declares.
pub fn package(text: &str) -> String {
    for l in text.lines() {
        let t = l.trim();
        if let Some(rest) = t.strip_prefix("package ") {
            return rest.trim_end_matches(';').trim().to_string();
        }
        if !(t.is_empty() || t.starts_with("//") || t.starts_with("/*") || t.starts_with('*') || t.starts_with('@')) {
            break;
        }
    }
    String::new()
}

/// The class a pick names, with its package: `shop.CartTest$Discounts`.
fn class_of(p: &Project, pick: &TestPick) -> Option<String> {
    let text = std::fs::read_to_string(&pick.file).ok()?;
    let pkg = package(&text);
    let mut names = pick.groups.clone();
    if pick.group {
        names.push(pick.name.clone());
    }
    if names.is_empty() {
        return None;
    }
    let _ = p;
    let class = names.join("$");
    Some(if pkg.is_empty() {
        class
    } else {
        format!("{pkg}.{class}")
    })
}

/// The filter that runs only these tests, in the build's own words.
pub fn filter(p: &Project, tool: Tool, picks: &[TestPick]) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    for pick in picks {
        let class = class_of(p, pick)?;
        let part = match (tool, pick.group) {
            // A class and the classes nested in it.
            (Tool::Maven, true) => format!("{class},{class}$*"),
            (Tool::Maven, false) => format!("{class}#{}", pick.name),
            (Tool::Gradle, true) => class.clone(),
            (Tool::Gradle, false) => format!("{class}.{}", pick.name),
            (Tool::Sbt, _) => class.split('$').next().unwrap_or_default().to_string(),
        };
        if !parts.contains(&part) {
            parts.push(part);
        }
    }
    Some(parts.join(","))
}

/// The build's arguments for a run of these tests (all of them for an empty filter).
pub fn args(tool: Tool, filter: &str) -> Vec<String> {
    match tool {
        Tool::Maven => {
            let mut a = vec!["test".to_string(), "-B".to_string()];
            if !filter.is_empty() {
                a.push(format!("-Dtest={filter}"));
                // Modules without such a test are not a failure.
                a.push("-Dsurefire.failIfNoSpecifiedTests=false".into());
            }
            a
        }
        Tool::Gradle => {
            let mut a = vec!["test".to_string(), "--console=plain".to_string()];
            for f in filter.split(',').filter(|f| !f.is_empty()) {
                a.push("--tests".into());
                a.push(f.to_string());
            }
            a
        }
        Tool::Sbt => {
            if filter.is_empty() {
                vec!["test".into()]
            } else {
                vec![format!("testOnly {}", filter.replace(',', " "))]
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_surefire_report_is_read_with_its_failure() {
        let cases = parse(include_str!("testdata/surefire.xml")).unwrap();
        assert_eq!(cases.len(), 3);
        assert_eq!(cases[0].name, "totalAddsEveryItem");
        assert_eq!(cases[0].outcome, Outcome::Passed);
        let f = &cases[2];
        assert_eq!(
            (f.class.as_str(), f.name.as_str(), f.outcome),
            ("shop.CartTest$Discounts", "tenPercentOff", Outcome::Failed)
        );
        assert_eq!(f.message, "expected: <900> but was: <899>");
        assert!(f.trace.contains("CartTest.java:29"));
        assert_eq!(groups_of(&f.class), ["CartTest", "Discounts"]);
    }

    #[test]
    fn junit_xml_of_other_tools_is_read() {
        // Gradle: brackets after the name, a skipped test, an error.
        let xml = r#"<?xml version="1.0"?><testsuite name="a.BTest" tests="3">
<testcase name="adds()" classname="a.BTest" time="0.5"/>
<testcase name="later()" classname="a.BTest" time="0"><skipped/></testcase>
<testcase name="breaks()" classname="a.BTest" time="0.01"><error type="java.lang.IllegalStateException">java.lang.IllegalStateException: no
	at a.BTest.breaks(BTest.kt:9)</error></testcase>
</testsuite>"#;
        let c = parse(xml).unwrap();
        assert_eq!(c[0].name, "adds");
        assert_eq!(c[0].millis, Some(500.0));
        assert_eq!(c[1].outcome, Outcome::Skipped);
        assert_eq!(c[2].outcome, Outcome::Failed);
        assert_eq!(c[2].message, "java.lang.IllegalStateException: no");
    }

    #[test]
    fn tests_are_found_in_java_with_nested_classes() {
        let java = r#"package shop;

import org.junit.jupiter.api.*;

class CartTest {
    @Test
    void totalAddsEveryItem() {}

    @org.junit.jupiter.api.Test
    void countMustBePositive() {}

    void helper() {}

    @Nested
    class Discounts {
        @ParameterizedTest
        @ValueSource(ints = {1, 2})
        void tenPercentOff(int x) {}
    }

    class NotNested {
        @Test void never() {}
    }
}
"#;
        let m = marks(Path::new("CartTest.java"), java);
        let named: Vec<(usize, String, bool)> = m
            .iter()
            .map(|m| {
                (
                    m.line,
                    [m.groups.clone(), vec![m.name.clone()]].concat().join("/"),
                    m.group,
                )
            })
            .collect();
        assert_eq!(
            named,
            [
                (4, "CartTest".to_string(), true),
                (6, "CartTest/totalAddsEveryItem".to_string(), false),
                (9, "CartTest/countMustBePositive".to_string(), false),
                (14, "CartTest/Discounts".to_string(), true),
                (17, "CartTest/Discounts/tenPercentOff".to_string(), false),
            ]
        );
        assert_eq!(package(java), "shop");
    }

    #[test]
    fn tests_are_found_in_kotlin() {
        let kt = "package shop\n\nimport kotlin.test.Test\n\nclass ReceiptTest {\n    @Test\n    fun `prints every line`() {}\n\n    @Test fun total() {}\n}\n";
        let m = marks(Path::new("ReceiptTest.kt"), kt);
        let names: Vec<&str> = m.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["ReceiptTest", "prints every line", "total"]);
        assert_eq!(m[1].line, 6);
    }

    #[test]
    fn each_build_is_told_which_tests_in_its_own_words() {
        assert_eq!(args(Tool::Maven, ""), ["test", "-B"]);
        assert_eq!(
            args(Tool::Maven, "a.B#c"),
            ["test", "-B", "-Dtest=a.B#c", "-Dsurefire.failIfNoSpecifiedTests=false"]
        );
        assert_eq!(
            args(Tool::Gradle, "a.B.c,a.D"),
            ["test", "--console=plain", "--tests", "a.B.c", "--tests", "a.D"]
        );
        assert_eq!(args(Tool::Sbt, "a.B,a.C"), ["testOnly a.B a.C"]);
    }

    #[test]
    fn traces_lose_the_frames_of_the_tools() {
        let t = "java.lang.AssertionError: x\n\tat org.junit.Assert.fail(Assert.java:1)\n\tat org.junit.Assert.x(Assert.java:2)\n\tat a.BTest.c(BTest.java:3)\n\tat java.base/jdk.internal.reflect.X(X.java:1)";
        assert_eq!(
            tidy(t),
            "java.lang.AssertionError: x\n\t…\n\tat a.BTest.c(BTest.java:3)\n\t…"
        );
    }
}
