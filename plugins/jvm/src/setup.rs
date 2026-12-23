//! Languages & Frameworks › JVM: the JDK in use and the language servers, downloaded
//! once. A project that needs a server not downloaded yet is offered it once.

use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use daedalus_ui::egui::{self, RichText, Ui, vec2};
use daedalus_ui::ext::{Extensions, SettingsPage};
use daedalus_ui::ide::{Ide, Tone};
use daedalus_ui::{theme, widgets};

use crate::fetch::{self, Fetch, Pinned};
use crate::{jdk, servers};

#[derive(Default)]
struct State {
    fetches: Vec<Fetch>,
    /// Projects already offered their servers in this window.
    offered: HashSet<PathBuf>,
    /// The JDKs found, read once per visit to the page.
    jdks: Option<Vec<jdk::Jdk>>,
}

pub fn register(x: &mut Extensions) {
    x.settings.push(SettingsPage {
        group: "Languages & Frameworks",
        name: "JVM",
        words: "java jdk jre kotlin scala language server jdtls eclipse download runtime java_home",
        ui: page,
    });
    x.ticks.push(tick);
}

fn start(ide: &mut Ide, p: &'static Pinned) {
    if ide.part::<State>().fetches.iter().any(|f| std::ptr::eq(f.pinned, p)) {
        return;
    }
    match Fetch::start(&ide.env, p) {
        Ok(f) => ide.part::<State>().fetches.push(f),
        Err(e) => ide.note(Tone::Info, "Not now", &e),
    }
}

fn tick(ide: &mut Ide) {
    jdk::remember(ide.settings.plugin.get(jdk::SETTING));
    // Downloads that ended.
    let fetches = std::mem::take(&mut ide.part::<State>().fetches);
    let mut going = Vec::new();
    let mut arrived = false;
    for f in fetches {
        match f.ended() {
            None => going.push(f),
            Some(Ok(())) => {
                arrived = true;
                ide.note(
                    Tone::Info,
                    &format!("{} is ready", f.pinned.name),
                    "It starts with the next file you open, and for every project after.",
                );
            }
            Some(Err(e)) => ide.note(Tone::Error, &format!("{} was not downloaded", f.pinned.name), &e),
        }
    }
    // The server starts once everything it needs is here.
    if arrived && going.is_empty() {
        ide.code.retry_missing();
    }
    if !going.is_empty() {
        ide.ctx.request_repaint_after(Duration::from_millis(250));
    }
    ide.part::<State>().fetches = going;
    // A project that wants a server it does not have is offered it, once.
    let Some(p) = ide.project.clone() else { return };
    if !ide.part::<State>().offered.insert(p.root.clone()) {
        return;
    }
    let wants_java = crate::build::tool(&p).is_some() || crate::build::holds(&p, &["java", "kt", "scala"]);
    if wants_java && jdk::all(&ide.env).is_empty() {
        ide.note(
            Tone::Warning,
            "No JDK was found",
            "Builds, runs and tests need one: install a JDK (adoptium.net, or your system's packages), or set JAVA_HOME.",
        );
    }
    let missing = servers::wanted_missing(&p, &ide.env);
    if missing.is_empty() {
        return;
    }
    let mb: u64 = missing.iter().map(|s| s.total()).sum::<u64>() / 1_000_000;
    let mut languages: Vec<&str> = Vec::new();
    for s in &missing {
        let l = match s.id {
            "kotlin" => "Kotlin",
            "metals" => "Scala",
            _ => "Java",
        };
        if !languages.contains(&l) {
            languages.push(l);
        }
    }
    let title = match languages.as_slice() {
        [one] => format!("Download the {one} language server?"),
        _ => format!("Download the {} language servers?", languages.join(" and ")),
    };
    let get: Rc<dyn Fn(&mut Ide)> = Rc::new(move |ide: &mut Ide| {
        for s in &missing {
            start(ide, s);
        }
    });
    ide.note_with(
        Tone::Info,
        &title,
        &format!(
            "Completion, errors as you type, Go to Declaration and Find Usages. {mb} MB, once for \
             every Daedalus IDE. Licences: Settings › Languages & Frameworks › JVM."
        ),
        vec![("Download".into(), get)],
    );
}

fn page(ui: &mut Ui, ide: &mut Ide) {
    let p = theme::p();
    let env = ide.env.clone();
    let small = |t: String| RichText::new(t).color(p.dim).font(theme::ui(12.0));
    ui.label(RichText::new("JDK").font(theme::semibold(13.0)).color(p.text));
    ui.add_space(4.0);
    let jdks = ide.part::<State>().jdks.get_or_insert_with(|| jdk::all(&env)).clone();
    if jdks.is_empty() {
        ui.label(
            RichText::new("No JDK was found. Install one (adoptium.net, or your system's packages), or set JAVA_HOME.")
                .color(p.red),
        );
    } else {
        let now = ide.settings.plugin.get(jdk::SETTING).cloned().unwrap_or_default();
        let mut items = vec!["The newest JDK".to_string()];
        items.extend(jdks.iter().map(|j| j.label(&env)));
        let at = jdks
            .iter()
            .position(|j| j.home.to_string_lossy() == now)
            .map_or(0, |i| i + 1);
        if let Some(i) = widgets::dropdown(ui, egui::Id::unique("jvm-jdk"), &items[at], &items, 520.0) {
            let v = if i == 0 {
                String::new()
            } else {
                jdks[i - 1].home.to_string_lossy().into_owned()
            };
            ide.settings.plugin.insert(jdk::SETTING.into(), v);
        }
        ui.label(small(
            "Runs, tests and builds use it (as JAVA_HOME). A project that asks for another Java version \
             is built with that one when it is here."
                .into(),
        ));
    }
    ui.add_space(12.0);
    ui.label(
        RichText::new("Language servers")
            .font(theme::semibold(13.0))
            .color(p.text),
    );
    ui.add_space(4.0);
    let fetches = ide.part::<State>().fetches.clone();
    for s in servers::pinned() {
        let here = fetch::installed(&env, s);
        let mb = s.total() / 1_000_000;
        widgets::popup_frame().fill(p.panel).inner_margin(10).show(ui, |ui| {
            ui.set_width(ui.available_width().min(560.0));
            ui.label(RichText::new(s.name).font(theme::semibold(13.0)).color(p.text));
            ui.label(small(format!("Version {} · {}. {mb} MB.", s.version, s.licence)));
            ui.add_space(4.0);
            ui.horizontal(|ui| match fetches.iter().find(|f| std::ptr::eq(f.pinned, s)) {
                Some(f) => {
                    let done = f.done.load(std::sync::atomic::Ordering::Relaxed) / 1_000_000;
                    let (r, _) = ui.allocate_exact_size(vec2(200.0, 4.0), egui::Sense::hover());
                    ui.painter().rect_filled(r, 2.0, p.line);
                    let mut full = r;
                    full.set_width((r.width() * f.part()).max(4.0));
                    ui.painter().rect_filled(full, 2.0, p.accent);
                    ui.label(small(format!("{done} of {mb} MB")));
                    if widgets::button(ui, "Stop", widgets::Look::Plain).clicked() {
                        f.cancel();
                    }
                }
                None if here => {
                    ui.label(RichText::new("On this computer").color(p.green));
                    if widgets::button(ui, "Remove", widgets::Look::Plain).clicked() {
                        match fetch::remove(&env, s) {
                            Ok(()) => ide.code.restart(),
                            Err(e) => ide.note(Tone::Error, "The server was not removed", &e),
                        }
                    }
                }
                None => {
                    if widgets::button(ui, "Download", widgets::Look::Main).clicked() {
                        start(ide, s);
                    }
                }
            });
        });
        ui.add_space(6.0);
    }
    ui.label(small(format!(
        "Kept in {}, for every Daedalus IDE on this computer.",
        env.short(&fetch::root(&env))
    )));
}
