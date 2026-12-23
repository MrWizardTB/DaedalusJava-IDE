//! Daedalus Java: the Daedalus Platform with the JVM plugin, for Java, Kotlin and Scala.
#![cfg_attr(windows, windows_subsystem = "windows")]

use daedalus_ui::egui::Color32;
use daedalus_ui::ext::Product;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Daedalus AI's helper is this program too: before anything else, nothing opens.
    if daedalus_ai::helper::main(&args) {
        return;
    }
    // The language servers are started through this program, which gives each
    // project its own place for their data.
    if let Some(code) = daedalus_plugin_jvm::helper(&args) {
        std::process::exit(code);
    }
    let product = Product {
        name: "Daedalus Java",
        folder: "Java1.0",
        version: env!("CARGO_PKG_VERSION"),
        releases: "",
        about: "For Java, Kotlin and Scala: Maven, Gradle and sbt, runs, tests and the debugger.",
        accent: Color32::from_rgb(0xe0, 0x8a, 0x55),
        tile: include_bytes!("../../brand/java.svg"),
        tile_small: include_bytes!("../../brand/java-small.svg"),
        plugins: vec![
            Box::new(daedalus_plugin_jvm::Jvm),
            Box::new(daedalus_plugin_database::Database),
            Box::new(daedalus_ai::DaedalusAi),
        ],
    };
    if let Err(e) = daedalus_ui::launch(product) {
        eprintln!("Daedalus Java did not start: {e}");
        std::process::exit(1);
    }
}
