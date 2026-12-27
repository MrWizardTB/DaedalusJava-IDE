# Daedalus Java 1.0.3

An IDE for Java, Kotlin and Scala, and for the web side of an application, on the [Daedalus Platform](https://github.com/MrWizardTB/DaedalusPlatform) 1.0.6.
Free and open source, under the [MIT licence](LICENSE).

- **Code help** from each language's own server: Eclipse JDT LS for Java, JetBrains' Kotlin
  language server, and Metals for Scala. Completion, errors as you type, quick fixes, go to
  declaration, usages, inlay hints (parameter names in Java; the types Scala worked out). None comes in the package: the IDE offers each the first
  time a project needs it, downloads it once for every Daedalus IDE, and checks it against
  its SHA-256 (see [packaging/servers.txt](packaging/servers.txt) for what and under which licence).
- **Builds**: Maven, Gradle and sbt, with their wrappers when the project has them, on the
  JDK you choose in Settings › Languages & Frameworks › JVM (found in JAVA_HOME, the PATH,
  /usr/lib/jvm, SDKMAN and ~/.jdks).
- **Running**: each `main` of the project (Java, Kotlin `MainKt`, Scala `@main` and objects),
  from the run widget or the margin; any Maven goal or Gradle task; a Java file by itself.
- **Tests**: JUnit through Surefire, Gradle or sbt; run a class, a nested class or one test
  from the margin, see them pass or fail in the Tests window, go to the failure.
- **Run configurations** as IntelliJ IDEA's: the JDK and VM options of each Application and
  Tests configuration, its arguments, folder, environment variables and `.env` file, what
  runs before it.
- **Debugger** of its own (JDWP, nothing to download): breakpoints with conditions,
  stepping, the stack, variables, fields and array items, simple expressions. For Maven and
  Gradle programs and tests and Java files run by themselves; sbt comes later.
- **The web**, as in [Daedalus Web](https://github.com/MrWizardTB/DaedalusWeb-IDE), whose plugin it
  carries: HTML, CSS, Sass, JavaScript, TypeScript, JSX, Vue, Svelte, Angular and Astro with
  their language servers, npm, pnpm, Yarn and Bun scripts, Node.js runs and debugging,
  Vitest and Jest, Prettier and ESLint, Emmet, a web page server, HTTP requests. Node.js and
  these servers come in the package.
  A front end in a folder of the project (`frontend/`, `src/main/webapp/`…) has its
  `package.json` scripts as run configurations of their own, run in that folder.
- **New projects**: Java, Kotlin and Scala on Maven; Java and Kotlin on Gradle; a Spring Boot
  web application (a JSON endpoint and a page that calls it); each with a test that runs.
  New Project also has the web's frameworks and starters.
- **Live templates** as IntelliJ IDEA's: `psvm`, `sout`, `soutv`, `fori`, `iter`, `ifn`,
  `tryc`, `test` and more for Java, and their kin for Kotlin, Scala and Groovy; Tab makes
  them into code. Settings › Editor › Live Templates lists them, turns them off and takes
  your own. Settings › Editor also has Code Editing, Code Style, File Encodings, File Types
  and Inlay Hints.
- XML (with LemMinX), properties, Groovy and Gradle files, YAML, TOML, JSON, Markdown and
  shell are coloured too; `pom.xml` and Gradle files have their icons.
- **Git**, local history, terminal, search everywhere (Shift Shift), Database, Daedalus AI,
  dark and light. The shortcuts are IntelliJ IDEA's.

Nothing of a project runs before you say that you trust it. The IDE has no telemetry. It
reaches the network only for what you ask: your builds, Git, npm, and the language servers
you choose to download (the Kotlin server is started with `--data-sharing=none`).

## Needs

- A JDK (17 or newer; 21 recommended), and Maven, Gradle or sbt for projects that use them.
- `curl` or `wget`, `tar`, `gzip` and `sha256sum` for the server downloads.
- Disk for the servers you choose: Java about 175 MB (with a Java 25 runtime when you have
  none), Kotlin 380 MB, Scala about 165 MB.

## Build

    scripts/bundle                              # Node.js, the web's servers, LemMinX, llama.cpp: once
    DAEDALUS_BUNDLED=$PWD/../.build/lib scripts/cargo-safe run -- FOLDER
    scripts/cargo-safe build --release && packaging/linux

This repository holds all the IDE's source code: `core/` contains the Daedalus core, Daedalus
Web's Web and Database plugins, and Daedalus Web's bundle script with the same pins, so one clone
builds the whole IDE.

    git clone https://github.com/MrWizardTB/DaedalusJava-IDE.git DaedalusJava
    cd DaedalusJava

Build from inside this folder: `.cargo/config.toml` puts the build in `../.build`, which the
editions share.

Tests: `scripts/cargo-safe test -p daedalus-plugin-jvm`. The debugger's test runs a real JVM;
with `DAEDALUS_DEBUG_PROJECTS` naming a folder of the Maven templates, built once, it also
debugs them through Maven, and with `DAEDALUS_DEBUG_GRADLE` naming the Java with Gradle one, a
Gradle test.

| Folder | |
|---|---|
| `app` | `main.rs`: the name, the logo and the list of plugins |
| `plugins/jvm` | Languages, JDKs, the servers and their downloads, builds, runs, tests, the debugger, new projects |
| `packaging` | The Linux packages, the licences, the downloaded servers' notice |
| `core/crates` | The Daedalus core: text, platform, UI and AI. Copied from [Daedalus Platform](https://github.com/MrWizardTB/DaedalusPlatform), branch `fast-v1`, commit 3d327ca |
| `core/plugins` | The Web and Database plugins. Copied from [Daedalus Web](https://github.com/MrWizardTB/DaedalusWeb-IDE), tag v1.0.6 |
| `core/assets` | The core's icons, fonts, themes and brand |
| `core/web` | Daedalus Web's bundle script with the pins and tools it reads (v1.0.6) |
| `brand` | Logo and tiles (from the Daedalus Studio brand) |

The Spring Boot logo in New Project is from [Simple Icons](https://simpleicons.org) (CC0);
Spring Boot is a trademark of its owner.
