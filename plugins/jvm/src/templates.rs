//! New projects written by Daedalus: Maven builds for Java, Kotlin and Scala, Gradle
//! builds for Java and Kotlin, and a Spring Boot web application; each with a program
//! and a test that runs. Maven 3.6.3 or newer builds them (Ubuntu 24.04 has 3.8.7),
//! Gradle 9 the Gradle ones, and the Java they build for is the newest JDK on this
//! computer.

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
const SPRING_BOOT: &str = "4.2.1";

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
        Template {
            id: "daedalus-java-gradle",
            name: "Java with Gradle",
            description: "A Java program built by Gradle (Kotlin DSL) with the application plugin, and a JUnit test.",
            icon: "java",
            files: java_gradle,
            open: "src/main/java/org/example/Main.java",
        },
        Template {
            id: "daedalus-kotlin-gradle",
            name: "Kotlin with Gradle",
            description: "A Kotlin program built by Gradle with the Kotlin JVM plugin, and a test with kotlin.test.",
            icon: "kotlin",
            files: kotlin_gradle,
            open: "src/main/kotlin/org/example/Main.kt",
        },
        Template {
            id: "daedalus-spring-boot",
            name: "Spring Boot",
            description: "A Spring Boot web application built by Maven: a JSON endpoint, a page that calls it, and tests.",
            icon: "spring",
            files: spring_boot,
            open: "src/main/java/org/example/GreetingController.java",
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

/// How the README says to build: Maven's commands.
const MAVEN: &str = "Build and test with Maven:\n\n```sh\nmvn test\nmvn compile exec:java\n```\n";
const GRADLE: &str = "Build and test with Gradle 9 or newer:\n\n```sh\ngradle test\ngradle run\n```\n\n`gradle wrapper` adds `./gradlew`, for those without Gradle.\n";

fn common(info: &ProjectInfo) -> Vec<(String, String)> {
    with_build(info, MAVEN)
}

fn with_build(info: &ProjectInfo, build: &str) -> Vec<(String, String)> {
    let mut readme = format!("# {}\n\n", info.title);
    if !info.description.is_empty() {
        readme.push_str(&format!("{}\n\n", info.description));
    }
    readme.push_str(build);
    readme.push_str("\nIn Daedalus Java, the toolbar runs the program, and the marks beside the tests run them.\n");
    vec![
        ("README.md".into(), readme),
        (
            ".gitignore".into(),
            "target/\nbuild/\n.gradle/\n.kotlin/\n.idea/\n*.iml\n.classpath\n.project\n.settings/\n.metals/\n.bloop/\n.bsp/\n.DS_Store\n".into(),
        ),
    ]
}

fn java(info: &ProjectInfo) -> Vec<(String, String)> {
    let mut files = common(info);
    files.push(("pom.xml".into(), pom(info, "", "", "", "")));
    files.extend(java_sources(info));
    files
}

fn java_sources(info: &ProjectInfo) -> Vec<(String, String)> {
    let mut files = Vec::new();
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

/// `settings.gradle.kts`: the project's name.
fn gradle_settings(info: &ProjectInfo) -> (String, String) {
    (
        "settings.gradle.kts".into(),
        format!("rootProject.name = \"{}\"\n", artifact(info)),
    )
}

fn java_gradle(info: &ProjectInfo) -> Vec<(String, String)> {
    let mut files = with_build(info, GRADLE);
    files.push(gradle_settings(info));
    files.push((
        "build.gradle.kts".into(),
        format!(
            r#"plugins {{
    application
}}

group = "org.example"
version = "1.0-SNAPSHOT"

repositories {{
    mavenCentral()
}}

dependencies {{
    testImplementation(platform("org.junit:junit-bom:{JUNIT}"))
    testImplementation("org.junit.jupiter:junit-jupiter")
    testRuntimeOnly("org.junit.platform:junit-platform-launcher")
}}

tasks.withType<JavaCompile>().configureEach {{
    options.release = {release}
    options.encoding = "UTF-8"
}}

application {{
    mainClass = "org.example.Main"
}}

tasks.test {{
    useJUnitPlatform()
}}
"#,
            release = release()
        ),
    ));
    files.extend(java_sources(info));
    files
}

fn kotlin_gradle(info: &ProjectInfo) -> Vec<(String, String)> {
    let mut files = with_build(info, GRADLE);
    files.push(gradle_settings(info));
    files.push((
        "build.gradle.kts".into(),
        format!(
            r#"plugins {{
    kotlin("jvm") version "{KOTLIN}"
    application
}}

group = "org.example"
version = "1.0-SNAPSHOT"

repositories {{
    mavenCentral()
}}

dependencies {{
    testImplementation(kotlin("test"))
}}

kotlin {{
    jvmToolchain({release})
}}

application {{
    mainClass = "org.example.MainKt"
}}

tasks.test {{
    useJUnitPlatform()
}}
"#,
            release = release()
        ),
    ));
    files.extend(kotlin_sources(info));
    files
}

fn spring_boot(info: &ProjectInfo) -> Vec<(String, String)> {
    let mut files = with_build(
        info,
        "Build and test with Maven, and start it:\n\n```sh\nmvn test\nmvn spring-boot:run\n```\n\nThen open http://localhost:8080.\n",
    );
    let description = if info.description.is_empty() {
        String::new()
    } else {
        format!("    <description>{}</description>\n", xml(&info.description))
    };
    files.push((
        "pom.xml".into(),
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<project xmlns="http://maven.apache.org/POM/4.0.0"
         xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"
         xsi:schemaLocation="http://maven.apache.org/POM/4.0.0 https://maven.apache.org/xsd/maven-4.0.0.xsd">
    <modelVersion>4.0.0</modelVersion>

    <parent>
        <groupId>org.springframework.boot</groupId>
        <artifactId>spring-boot-starter-parent</artifactId>
        <version>{SPRING_BOOT}</version>
        <relativePath/>
    </parent>

    <groupId>org.example</groupId>
    <artifactId>{artifact}</artifactId>
    <version>1.0-SNAPSHOT</version>
    <name>{title}</name>
{description}
    <properties>
        <java.version>{release}</java.version>
    </properties>

    <dependencies>
        <dependency>
            <groupId>org.springframework.boot</groupId>
            <artifactId>spring-boot-starter-webmvc</artifactId>
        </dependency>
        <dependency>
            <groupId>org.springframework.boot</groupId>
            <artifactId>spring-boot-starter-webmvc-test</artifactId>
            <scope>test</scope>
        </dependency>
    </dependencies>

    <build>
        <plugins>
            <plugin>
                <groupId>org.springframework.boot</groupId>
                <artifactId>spring-boot-maven-plugin</artifactId>
            </plugin>
        </plugins>
    </build>
</project>
"#,
            artifact = artifact(info),
            title = xml(&info.title),
            release = release(),
        ),
    ));
    files.push((
        "src/main/java/org/example/Application.java".into(),
        format!(
            r#"package org.example;

import org.springframework.boot.SpringApplication;
import org.springframework.boot.autoconfigure.SpringBootApplication;

/** {title}. */
@SpringBootApplication
public class Application {{
    public static void main(String[] args) {{
        SpringApplication.run(Application.class, args);
    }}
}}
"#,
            title = info.title
        ),
    ));
    files.push((
        "src/main/java/org/example/GreetingController.java".into(),
        r#"package org.example;

import org.springframework.web.bind.annotation.GetMapping;
import org.springframework.web.bind.annotation.RequestParam;
import org.springframework.web.bind.annotation.RestController;

/** The JSON the page asks for. */
@RestController
public class GreetingController {
    public record Greeting(String message) {}

    @GetMapping("/api/greeting")
    public Greeting greeting(@RequestParam(defaultValue = "world") String name) {
        return new Greeting("Hello, " + name + "!");
    }
}
"#
        .into(),
    ));
    files.push((
        "src/main/resources/application.properties".into(),
        format!("spring.application.name={}\n", artifact(info)),
    ));
    files.push((
        "src/main/resources/static/index.html".into(),
        format!(
            r#"<!doctype html>
<html lang="en">
<head>
    <meta charset="utf-8">
    <meta name="viewport" content="width=device-width, initial-scale=1">
    <title>{title}</title>
    <link rel="stylesheet" href="style.css">
</head>
<body>
    <main>
        <h1>{title}</h1>
        <form id="ask">
            <input id="name" value="world" aria-label="Name">
            <button>Greet</button>
        </form>
        <p id="answer"></p>
    </main>
    <script src="app.js"></script>
</body>
</html>
"#,
            title = xml(&info.title)
        ),
    ));
    files.push((
        "src/main/resources/static/app.js".into(),
        r#"// Asks the application for a greeting and shows it.
const form = document.getElementById("ask");
const answer = document.getElementById("answer");

async function greet() {
    const name = document.getElementById("name").value;
    const response = await fetch(`/api/greeting?name=${encodeURIComponent(name)}`);
    const { message } = await response.json();
    answer.textContent = message;
}

form.addEventListener("submit", (event) => {
    event.preventDefault();
    greet();
});
greet();
"#
        .into(),
    ));
    files.push((
        "src/main/resources/static/style.css".into(),
        "body {\n    font-family: system-ui, sans-serif;\n    margin: 4rem auto;\n    max-width: 32rem;\n    padding: 0 1rem;\n}\n\ninput, button {\n    font: inherit;\n    padding: 0.4rem 0.6rem;\n}\n".into(),
    ));
    files.push((
        "src/test/java/org/example/ApplicationTest.java".into(),
        r#"package org.example;

import static org.junit.jupiter.api.Assertions.assertEquals;

import org.junit.jupiter.api.Test;
import org.springframework.boot.test.context.SpringBootTest;

@SpringBootTest
class ApplicationTest {
    @Test
    void contextLoads() {}

    @Test
    void greetsByName() {
        assertEquals("Hello, Ada!", new GreetingController().greeting("Ada").message());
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
    files.extend(kotlin_sources(info));
    files
}

fn kotlin_sources(info: &ProjectInfo) -> Vec<(String, String)> {
    let mut files = Vec::new();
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
            let Some((_, pom)) = files.iter().find(|(p, _)| p == "pom.xml") else {
                let build = &files.iter().find(|(p, _)| p == "build.gradle.kts").unwrap().1;
                assert!(build.contains("mainClass = \"org.example."), "{}", t.id);
                assert!(!build.contains("{release}"));
                continue;
            };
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
