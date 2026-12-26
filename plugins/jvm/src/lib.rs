//! Java, Kotlin and Scala: their languages, servers, builds, runs and tests.

mod build;
pub mod debug;
mod fetch;
mod frontend;
mod jdk;
pub mod jdwp;
mod languages;
mod runs;

#[doc(hidden)]
pub use runs::gradle_script;
mod servers;
mod setup;
mod snippets;
mod templates;
mod testing;

use daedalus_ui::ext::{Extensions, Plugin};

pub struct Jvm;

/// Work this program does for the plugin instead of opening a window: `None` when
/// the arguments ask for none.
pub fn helper(args: &[String]) -> Option<i32> {
    servers::helper(args)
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
        x.core.servers.extend(servers::all());
        x.core.run_types.extend(runs::all());
        x.core.run_types.push(std::sync::Arc::new(frontend::Scripts));
        x.core.templates.extend(templates::all());
        x.core.live_templates.extend(snippets::templates());
        setup::register(x);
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
