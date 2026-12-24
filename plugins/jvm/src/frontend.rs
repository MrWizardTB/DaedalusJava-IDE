//! The web part of a JVM project, as IntelliJ IDEA has it: the scripts of a package.json
//! in a folder of the project (`frontend/`, `src/main/frontend/`…), run in that folder.
//! A package.json at the top is Daedalus Web's own: its npm configurations run those.

use std::path::{Path, PathBuf};

use daedalus_ui::platform::env::Env;
use daedalus_ui::platform::ext::{FieldKind, Launch, RunConfig, RunField, RunType};
use daedalus_ui::platform::project::Project;
use serde_json::Value;

use crate::runs::words;

pub struct Scripts;

/// Folders never looked in for a package.json.
const SKIP: [&str; 6] = ["node_modules", "target", "build", "out", "dist", "bin"];

/// The folders, one or two levels down (three under `src/main`), that hold a
/// package.json with scripts, by name.
fn folders(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let look = |dir: &Path, depth: usize, out: &mut Vec<String>| {
        let mut stack = vec![(dir.to_path_buf(), depth)];
        while let Some((d, left)) = stack.pop() {
            let Ok(list) = std::fs::read_dir(&d) else { continue };
            let mut found: Vec<PathBuf> = list
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .filter(|p| {
                    let n = p.file_name().and_then(|n| n.to_str()).unwrap_or(".");
                    !n.starts_with('.') && !SKIP.contains(&n)
                })
                .collect();
            found.sort();
            for f in found.into_iter().rev() {
                if scripts(&f.join("package.json")).is_some_and(|s| !s.is_empty())
                    && let Ok(rel) = f.strip_prefix(root)
                {
                    out.push(rel.to_string_lossy().replace('\\', "/"));
                } else if left > 1 {
                    stack.push((f, left - 1));
                }
            }
        }
    };
    look(root, 2, &mut out);
    look(&root.join("src/main"), 1, &mut out);
    out.sort();
    out.dedup();
    out.truncate(6);
    out
}

/// The names of a package.json's scripts, in its order.
fn scripts(manifest: &Path) -> Option<Vec<String>> {
    let text = std::fs::read_to_string(manifest).ok()?;
    let m: Value = serde_json::from_str(&text).ok()?;
    Some(m["scripts"].as_object()?.keys().cloned().collect())
}

/// The package manager of a folder, by its lock file, as Daedalus Web chooses it.
fn manager(dir: &Path) -> &'static str {
    [
        ("pnpm-lock.yaml", "pnpm"),
        ("yarn.lock", "yarn"),
        ("bun.lock", "bun"),
        ("bun.lockb", "bun"),
    ]
    .into_iter()
    .find(|l| dir.join(l.0).exists())
    .map_or("npm", |l| l.1)
}

fn config(folder: &str, script: &str) -> RunConfig {
    RunConfig {
        name: format!("{folder}: {script}"),
        kind: "npm-folder".into(),
        target: script.into(),
        dir: folder.into(),
        ..RunConfig::default()
    }
}

impl RunType for Scripts {
    fn id(&self) -> &'static str {
        "npm-folder"
    }
    fn name(&self) -> &'static str {
        "npm script in a folder"
    }
    fn icon(&self) -> &'static str {
        "nodejs"
    }
    fn target_label(&self) -> &'static str {
        "Script"
    }
    fn fields(&self, _p: &Project) -> Vec<RunField> {
        vec![RunField {
            key: "manager",
            label: "Package manager",
            hint: "As the folder's lock file says".into(),
            kind: FieldKind::Choice(["npm", "pnpm", "yarn", "bun"].map(String::from).to_vec()),
        }]
    }
    fn detect(&self, p: &Project) -> Vec<RunConfig> {
        // What one starts most comes first.
        let order = ["dev", "start", "serve", "build", "test"];
        let mut out = Vec::new();
        for folder in folders(&p.root) {
            let mut names = scripts(&p.root.join(&folder).join("package.json")).unwrap_or_default();
            names.sort_by_key(|n| (order.iter().position(|o| o == n).unwrap_or(order.len()), n.clone()));
            out.extend(names.iter().take(5).map(|n| config(&folder, n)));
        }
        out
    }
    fn launch(&self, c: &RunConfig, p: &Project, env: &Env) -> Result<Launch, String> {
        let script = c.target.trim();
        if script.is_empty() {
            return Err("Say which script of the folder's package.json to run.".into());
        }
        if c.dir.trim().is_empty() {
            return Err("Say which folder's package.json: its scripts run in that folder.".into());
        }
        let dir = p.root.join(c.dir.trim());
        let names = scripts(&dir.join("package.json"))
            .ok_or_else(|| format!("{} has no readable package.json with scripts.", c.dir.trim()))?;
        if !names.iter().any(|n| n == script) {
            return Err(format!("{}/package.json has no script \"{script}\".", c.dir.trim()));
        }
        let chosen = match c.option("manager").trim() {
            "" => manager(&dir),
            m => ["npm", "pnpm", "yarn", "bun"]
                .into_iter()
                .find(|k| *k == m)
                .unwrap_or("npm"),
        };
        let program = env.find(chosen).ok_or_else(|| format!("{chosen} was not found."))?;
        let mut l = Launch::new(program, &["run", script]);
        let extra = words(&c.args);
        if !extra.is_empty() {
            if chosen == "npm" {
                l.args.push("--".into());
            }
            l.args.extend(extra);
        }
        // The platform runs it in the configuration's folder.
        Ok(l)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_scripts_of_a_folder_and_not_of_the_top_or_node_modules() {
        let d = std::env::temp_dir().join(format!("daedalus-frontend-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let put = |rel: &str, text: &str| {
            let f = d.join(rel);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, text).unwrap();
        };
        let with = r#"{"scripts":{"build":"tsc","dev":"vite"}}"#;
        put("package.json", with);
        put("frontend/package.json", with);
        put("frontend/node_modules/x/package.json", with);
        put("src/main/web/package.json", with);
        put("docs/package.json", r#"{"name":"no scripts"}"#);
        put("frontend/yarn.lock", "");
        assert_eq!(folders(&d), vec!["frontend".to_string(), "src/main/web".to_string()]);
        assert_eq!(manager(&d.join("frontend")), "yarn");
        let p = Project::open(&d).unwrap();
        let found = Scripts.detect(&p);
        assert_eq!(found[0].name, "frontend: dev");
        assert_eq!(found[0].dir, "frontend");
        assert_eq!(found.len(), 4);
        let _ = std::fs::remove_dir_all(&d);
    }
}
