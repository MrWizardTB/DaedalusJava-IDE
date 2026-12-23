//! New projects written by Daedalus: Maven builds for Java, Kotlin and Scala, each
//! with a program and a test that runs. Maven 3.6.3 or newer builds them (Ubuntu 24.04
//! has 3.8.7), and the Java they build for is the newest JDK on this computer.

use daedalus_ui::platform::env::Env;
use daedalus_ui::platform::ext::{ProjectInfo, Template};

use crate::jdk;

/// Versions written into new projects (December 2026; Surefire stays on 3.5 because
/// 3.7 wants Maven 3.9).
const COMPILER: &str = "3.16.0";
const SUREFIRE: &str = "3.5.6";
const JUNIT: &str = "6.1.3";
const KOTLIN: &str = "2.5.0";
const SCALA: &str = "3.10.1";
const SCALA_PLUGIN: &str = "4.10.2";
const EXEC: &str = "3.6.3";

pub fn all() -> Vec<Template> {
    vec![
        Template {
            id: "daedalus-java-maven",
            name: "Java",
            description: "A Java program built by Maven, with a JUnit test. Run it from the toolbar; run the test from the mark beside it.",
            icon: "java",
            files: java,
            open: "src/main/java/org/example/Main.java",
        },
        Template {
            id: "daedalus-kotlin-maven",
            name: "Kotlin",
            description: "A Kotlin program built by Maven with the Kotlin plugin, and a test with kotlin.test on JUnit.",
            icon: "kotlin",
            files: kotlin,
            open: "src/main/kotlin/org/example/Main.kt",
        },
        Template {
            id: "daedalus-scala-maven",
            name: "Scala",
            description: "A Scala 3 program built by Maven with the Scala plugin, and a JUnit test.",
            icon: "scala",
            files: scala,
            open: "src/main/scala/org/example/Main.scala",
        },
    ]
}

/// The Java to build for: the newest JDK here, or 21 when none is found yet.
fn release() -> u32 {
    let env = Env::new("");
    jdk::all(&env)
        .into_iter()
        .find(|j| j.compiler)
        .map_or(21, |j| j.major.max(17))
}

/// A Maven artifact id: lower case, words joined by `-`.
fn artifact(info: &ProjectInfo) -> String {
    let mut out = String::new();
    for c in info.name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-').to_string();
    if out.is_empty() { "app".into() } else { out }
}

/// Text that is safe inside XML.
fn xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn pom(info: &ProjectInfo, properties: &str, dependencies: &str, plugins: &str, sources: &str) -> String {
    let description = if info.description.is_empty() {
        String::new()
    } else {
        format!("    <description>{}</description>\n", xml(&info.description))
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<project xmlns="http://maven.apache.org/POM/4.0.0"
         xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"
         xsi:schemaLocation="http://maven.apache.org/POM/4.0.0 https://maven.apache.org/xsd/maven-4.0.0.xsd">
    <modelVersion>4.0.0</modelVersion>

    <groupId>org.example</groupId>
    <artifactId>{artifact}</artifactId>
    <version>1.0-SNAPSHOT</version>
    <name>{title}</name>
{description}
    <properties>
        <maven.compiler.release>{release}</maven.compiler.release>
        <project.build.sourceEncoding>UTF-8</project.build.sourceEncoding>
{properties}    </properties>

    <dependencies>
{dependencies}        <dependency>
            <groupId>org.junit.jupiter</groupId>
            <artifactId>junit-jupiter</artifactId>
            <version>{JUNIT}</version>
            <scope>test</scope>
        </dependency>
    </dependencies>

    <build>
{sources}        <plugins>
{plugins}            <plugin>
                <groupId>org.apache.maven.plugins</groupId>
                <artifactId>maven-compiler-plugin</artifactId>
                <version>{COMPILER}</version>
            </plugin>
            <plugin>
                <groupId>org.apache.maven.plugins</groupId>
                <artifactId>maven-surefire-plugin</artifactId>
                <version>{SUREFIRE}</version>
            </plugin>
            <plugin>
                <groupId>org.codehaus.mojo</groupId>
                <artifactId>exec-maven-plugin</artifactId>
                <version>{EXEC}</version>
                <configuration>
                    <mainClass>{main}</mainClass>
                </configuration>
            </plugin>
        </plugins>
    </build>
</project>
"#,
        artifact = artifact(info),
        title = xml(&info.title),
        release = release(),
        main = "org.example.Main",
    )
}

fn common(info: &ProjectInfo) -> Vec<(String, String)> {
    let mut readme = format!("# {}\n\n", info.title);
    if !info.description.is_empty() {
        readme.push_str(&format!("{}\n\n", info.description));
    }
    readme.push_str(
        "Build and test with Maven:\n\n```sh\nmvn test\nmvn compile exec:java\n```\n\nIn Daedalus Java, the toolbar runs the program, and the marks beside the tests run them.\n",
    );
    vec![
        ("README.md".into(), readme),
        (
            ".gitignore".into(),
            "target/\n.idea/\n*.iml\n.classpath\n.project\n.settings/\n.metals/\n.bloop/\n.bsp/\n.DS_Store\n".into(),
        ),
    ]
}

fn java(info: &ProjectInfo) -> Vec<(String, String)> {
    let mut files = common(info);
    files.push(("pom.xml".into(), pom(info, "", "", "", "")));
    files.push((
        "src/main/java/org/example/Main.java".into(),
        format!(
            r#"package org.example;

/** {title}. */
public class Main {{
    /** A greeting for someone. */
    public static String greet(String name) {{
        return "Hello, " + name + "!";
    }}

    public static void main(String[] args) {{
        System.out.println(greet(args.length > 0 ? args[0] : "world"));
    }}
}}
"#,
            title = info.title
        ),
    ));
    files.push((
        "src/test/java/org/example/MainTest.java".into(),
        r#"package org.example;

import static org.junit.jupiter.api.Assertions.assertEquals;

import org.junit.jupiter.api.Test;

class MainTest {
    @Test
    void greetsByName() {
        assertEquals("Hello, Ada!", Main.greet("Ada"));
    }
}
"#
        .into(),
    ));
    files
}

fn kotlin(info: &ProjectInfo) -> Vec<(String, String)> {
    let mut files = common(info);
    let properties = format!(
        "        <kotlin.version>{KOTLIN}</kotlin.version>\n        <kotlin.compiler.jvmTarget>{}</kotlin.compiler.jvmTarget>\n",
        release()
    );
    let dependencies = r#"        <dependency>
            <groupId>org.jetbrains.kotlin</groupId>
            <artifactId>kotlin-stdlib</artifactId>
            <version>${kotlin.version}</version>
        </dependency>
        <dependency>
            <groupId>org.jetbrains.kotlin</groupId>
            <artifactId>kotlin-test-junit5</artifactId>
            <version>${kotlin.version}</version>
            <scope>test</scope>
        </dependency>
"#;
    let plugins = r#"            <plugin>
                <groupId>org.jetbrains.kotlin</groupId>
                <artifactId>kotlin-maven-plugin</artifactId>
                <version>${kotlin.version}</version>
                <extensions>true</extensions>
            </plugin>
"#;
    let sources = "        <sourceDirectory>src/main/kotlin</sourceDirectory>\n        <testSourceDirectory>src/test/kotlin</testSourceDirectory>\n";
    let pom = pom(info, &properties, dependencies, plugins, sources).replace(
        "<mainClass>org.example.Main</mainClass>",
        "<mainClass>org.example.MainKt</mainClass>",
    );
    files.push(("pom.xml".into(), pom));
    files.push((
        "src/main/kotlin/org/example/Main.kt".into(),
        format!(
            r#"package org.example

/** {title}: a greeting for someone. */
fun greet(name: String): String = "Hello, $name!"

fun main(args: Array<String>) {{
    println(greet(args.firstOrNull() ?: "world"))
}}
"#,
            title = info.title
        ),
    ));
    files.push((
        "src/test/kotlin/org/example/MainTest.kt".into(),
        r#"package org.example

import kotlin.test.Test
import kotlin.test.assertEquals

class MainTest {
    @Test
    fun greetsByName() {
        assertEquals("Hello, Ada!", greet("Ada"))
    }
}
"#
        .into(),
    ));
    files
}

fn scala(info: &ProjectInfo) -> Vec<(String, String)> {
    let mut files = common(info);
    let properties = format!("        <scala.version>{SCALA}</scala.version>\n");
    let dependencies = r#"        <dependency>
            <groupId>org.scala-lang</groupId>
            <artifactId>scala3-library_3</artifactId>
            <version>${scala.version}</version>
        </dependency>
"#;
    let plugins = format!(
        r#"            <plugin>
                <groupId>net.alchim31.maven</groupId>
                <artifactId>scala-maven-plugin</artifactId>
                <version>{SCALA_PLUGIN}</version>
                <executions>
                    <execution>
                        <goals>
                            <goal>compile</goal>
                            <goal>testCompile</goal>
                        </goals>
                    </execution>
                </executions>
            </plugin>
"#
    );
    let sources = "        <sourceDirectory>src/main/scala</sourceDirectory>\n        <testSourceDirectory>src/test/scala</testSourceDirectory>\n";
    files.push((
        "pom.xml".into(),
        pom(info, &properties, dependencies, &plugins, sources),
    ));
    files.push((
        "src/main/scala/org/example/Main.scala".into(),
        format!(
            r#"package org.example

/** {title}. */
object Main:
  /** A greeting for someone. */
  def greet(name: String): String = s"Hello, $name!"

  def main(args: Array[String]): Unit =
    println(greet(args.headOption.getOrElse("world")))
"#,
            title = info.title
        ),
    ));
    files.push((
        "src/test/scala/org/example/MainTest.scala".into(),
        r#"package org.example

import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Test

class MainTest:
  @Test
  def greetsByName(): Unit =
    assertEquals("Hello, Ada!", Main.greet("Ada"))
"#
        .into(),
    ));
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_write_what_they_open_and_a_pom_that_parses() {
        let info = ProjectInfo::new("My Shop & Co", "Tea <and> cups", "Ada");
        for t in all() {
            let files = (t.files)(&info);
            assert!(files.iter().any(|(p, _)| p == t.open), "{} opens {}", t.id, t.open);
            let pom = &files.iter().find(|(p, _)| p == "pom.xml").unwrap().1;
            roxmltree::Document::parse(pom).unwrap_or_else(|e| panic!("{}: {e}", t.id));
            assert!(pom.contains("<artifactId>my-shop-co</artifactId>"));
            assert!(pom.contains("Tea &lt;and&gt; cups"));
            // Maven's own `${…}` stay; ours are all filled.
            assert!(
                !pom.replace("${", "").contains('{'),
                "{}: a placeholder was left in the pom",
                t.id
            );
        }
    }
}

#[cfg(test)]
mod written {
    use super::*;

    /// Writes each template into `$DAEDALUS_TEMPLATES/<id>`, to build them with Maven.
    #[test]
    #[ignore = "writes projects for a real build"]
    fn write_every_template() {
        let to = std::path::PathBuf::from(std::env::var("DAEDALUS_TEMPLATES").expect("DAEDALUS_TEMPLATES"));
        let info = ProjectInfo::new("hello-shop", "A first program.", "Ada");
        for t in all() {
            for (path, text) in (t.files)(&info) {
                let p = to.join(t.id).join(path);
                std::fs::create_dir_all(p.parent().unwrap()).unwrap();
                std::fs::write(p, text).unwrap();
            }
        }
    }
}
