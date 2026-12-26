//! Daedalus Java: the Daedalus Platform with the JVM plugin, for Java, Kotlin and Scala,
//! and Daedalus Web's plugins for the web side of an application.
#![cfg_attr(windows, windows_subsystem = "windows")]

use daedalus_ui::egui::Color32;
use daedalus_ui::ext::Product;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Daedalus AI's helper is this program too: before anything else, nothing opens.
    if daedalus_ai::helper::main(&args) {
        return;
    }
    // The run configuration "Web page" starts this program as its server.
    if args.first().is_some_and(|a| a == daedalus_plugin_web::SERVE) {
        if let Err(e) = daedalus_plugin_web::serve(&args[1..]) {
            eprintln!("{e}");
            std::process::exit(1);
        }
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
        releases: "MrWizardTB/DaedalusJava-IDE",
        about: "For Java, Kotlin and Scala: Maven, Gradle and sbt, runs, tests and the debugger; and for the web: HTML, CSS, JavaScript, TypeScript and npm.",
        // The working IDE keeps the blue of focus and selection, as every Daedalus IDE;
        // the brand's orange is in the tile, the splash, Welcome and About.
        accent: Color32::from_rgb(0x5b, 0x7b, 0xff),
        tile: include_bytes!("../../brand/java.svg"),
        tile_small: include_bytes!("../../brand/java-small.svg"),
        // The JVM first: its run types and file icons win over the web's for its files.
        plugins: vec![
            Box::new(daedalus_plugin_jvm::Jvm),
            Box::new(daedalus_plugin_web::Web),
            Box::new(daedalus_plugin_database::Database),
            Box::new(daedalus_ai::DaedalusAi),
        ],
    };
    if let Err(e) = daedalus_ui::launch(product) {
        eprintln!("Daedalus Java did not start: {e}");
        std::process::exit(1);
    }
}
