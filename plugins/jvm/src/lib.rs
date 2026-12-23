//! Java, Kotlin and Scala: their languages, servers, builds, runs and tests.

mod languages;

use daedalus_ui::ext::{Extensions, Plugin};

pub struct Jvm;

/// Work this program does for the plugin instead of opening a window: `None` when
/// the arguments ask for none.
pub fn helper(_args: &[String]) -> Option<i32> {
    None
}

impl Plugin for Jvm {
    fn id(&self) -> &'static str {
        "jvm"
    }
    fn name(&self) -> &'static str {
        "JVM"
    }
    fn description(&self) -> &'static str {
        "Java, Kotlin and Scala with Maven, Gradle and sbt: language servers, runs, tests and the debugger."
    }
    fn logo(&self) -> Option<&'static [u8]> {
        Some(include_bytes!("../logo.svg"))
    }
    fn category(&self) -> &'static str {
        "Languages & Frameworks"
    }
    fn register(&self, x: &mut Extensions) {
        languages::register(&mut x.core);
        x.core.generated_dirs.extend([
            "target",
            "build",
            "out",
            ".gradle",
            ".kotlin",
            ".metals",
            ".bloop",
            ".bsp",
            ".scala-build",
        ]);
    }
}
