//! What both the CLI and the MCP server can do. Each returns the text to show.
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use crate::resolve;
use crate::store::{self, Hatchling, Result};

/// Enough of an id to read and to look up; the full one is in hatch.lock.
pub fn short(id: &str) -> &str {
    id.get(..16).unwrap_or(id)
}

fn line(h: &Hatchling) -> String {
    let touches = if h.touches.is_empty() { "nothing outside itself".into() } else { h.touches.join(", ") };
    format!("{}  [{} · set {}]\n    {}\n    id {} · {} tests · {} · touches: {}\n", h.manifest.name, h.manifest.slot, h.manifest.set, h.manifest.summary, short(&h.id), h.tests, licence(h), touches)
}

fn licence(h: &Hatchling) -> String {
    match &h.manifest.credit {
        Some(name) => format!("MIT, credit {name}"),
        None => h.manifest.license().into(),
    }
}

const MIT: &str = "Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the \"Software\"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
";

/// The notices an app has to ship for the modules that ask for credit.
fn credits(set: &resolve::Set) -> Option<String> {
    let owed: String = set
        .values()
        .filter_map(|h| h.manifest.credit.as_ref().map(|c| format!("- {}: Copyright (c) {c}\n", h.manifest.name)))
        .collect();
    (!owed.is_empty()).then(|| format!("# Credits\n\nShip this file with your app. These modules are MIT licensed:\n\n{owed}\n{MIT}"))
}

/// Every word must appear somewhere; an empty query lists everything.
pub fn search(query: &str) -> Result<String> {
    let words: Vec<String> = query.to_lowercase().split_whitespace().map(String::from).collect();
    let found: String = store::all()?
        .iter()
        .filter(|h| {
            let m = &h.manifest;
            let text = format!("{} {} {} {}", m.name, m.slot, m.set, m.summary).to_lowercase();
            words.iter().all(|w| text.contains(w))
        })
        .map(line)
        .collect();
    Ok(if found.is_empty() { format!("nothing matches {query:?}; search with fewer words") } else { found })
}

pub fn show(names: &[String]) -> Result<String> {
    if names.is_empty() {
        return Err("show what?".into());
    }
    let all: Result<Vec<String>> = names.iter().map(|n| show_one(n)).collect();
    Ok(all?.join("\n"))
}

fn show_one(name: &str) -> Result<String> {
    let h = store::get(name)?;
    let needs = h.pins.iter().map(|(n, id)| format!("{n}@{}", short(id))).collect::<Vec<_>>().join(", ");
    Ok(format!("{}    needs: {}\n    usage: {}\n\n{}", line(&h), if needs.is_empty() { "nothing" } else { &needs }, h.manifest.usage, h.code))
}

fn lock(project: &Path) -> BTreeMap<String, String> {
    fs::read_to_string(project.join("hatch.lock")).ok().and_then(|s| toml::from_str(&s).ok()).unwrap_or_default()
}

/// Copies modules and their dependencies into a cargo project. `uses` swaps a
/// dependency for another module in the same slot: ("theme", "light-theme").
pub fn add(names: &[String], uses: &[(String, String)], project: &Path, force: bool) -> Result<String> {
    if !project.join("Cargo.toml").exists() {
        return Err(format!("no Cargo.toml in {}; run `cargo init` there first", project.display()));
    }
    let mut locked = lock(project);
    // Alias (the name code imports) to the module that fills it. These are
    // choices the resolver must keep.
    let mut fixed = BTreeMap::new();
    for (alias, id) in &locked {
        fixed.insert(alias.clone(), store::get_id(id)?);
    }
    let mut wanted = BTreeMap::new();
    for n in names {
        let h = store::get(n)?;
        wanted.insert(h.manifest.name.clone(), h);
    }
    for (alias, other) in uses {
        let (expected, h) = (store::get(alias)?, store::get(other)?);
        if expected.manifest.slot != h.manifest.slot {
            return Err(format!("{other} fills {}, but {alias} needs {}", h.manifest.slot, expected.manifest.slot));
        }
        wanted.insert(alias.clone(), h);
    }
    fixed.extend(wanted);
    let set = resolve::resolve(fixed, BTreeMap::new())?;
    // A substitute was never tested with these dependents, so test it now.
    if !uses.is_empty() {
        resolve::check(&set)?;
    }
    let dir = project.join("src/hatchlings");
    let path = |alias: &str| dir.join(format!("{}.rs", resolve::module(alias)));

    // Check everything before writing anything.
    for (alias, h) in &set {
        let Ok(on_disk) = fs::read_to_string(path(alias)) else { continue };
        let pristine = locked.get(alias).and_then(|id| store::get_id(id).ok()).is_some_and(|old| old.code == on_disk);
        if !force && !pristine && on_disk != h.code {
            return Err(format!("{} was edited in this project; not overwriting it (use force to replace)", path(alias).display()));
        }
    }
    let crates = resolve::crates(&set)?;
    let manifest = store::read(&project.join("Cargo.toml"))?.parse::<toml::Table>().map_err(|e| e.to_string())?;
    let mut missing = Vec::new();
    for (name, version) in &crates {
        match manifest.get("dependencies").and_then(|d| d.get(name)) {
            None => missing.push(format!("{name}@{version}")),
            Some(have) => {
                let have = have.as_str().or_else(|| have.get("version").and_then(|v| v.as_str()));
                if let Some(have) = have {
                    resolve::newer(have, version).ok_or(format!("this project has {name} {have}, but the modules need {version}"))?;
                }
            }
        }
    }

    let mut modules = String::from("// Written by `hatch add`. Versions are pinned in hatch.lock.\n#![allow(dead_code)]\n");
    let mut report = String::new();
    for (alias, h) in &set {
        store::write(&path(alias), &h.code)?;
        modules.push_str(&format!("pub mod {};\n", resolve::module(alias)));
        locked.insert(alias.clone(), h.id.clone());
        report.push_str(&format!("added {alias} ({} {})\n    {}\n", h.manifest.name, short(&h.id), h.manifest.usage));
    }
    store::write(&dir.join("mod.rs"), &modules)?;
    if let Some(text) = credits(&set) {
        store::write(&dir.join("CREDITS.md"), &text)?;
        report.push_str("Some modules require credit: ship src/hatchlings/CREDITS.md with the app.\n");
    } else {
        let _ = fs::remove_file(dir.join("CREDITS.md"));
    }
    store::write(&project.join("hatch.lock"), &toml::to_string(&locked).map_err(|e| e.to_string())?)?;

    for dependency in missing {
        let out = store::cargo().args(["add", "--quiet", &dependency]).current_dir(project).output().map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(format!("cargo add {dependency} failed: {}", String::from_utf8_lossy(&out.stderr)));
        }
    }
    let toolchain = project.join("rust-toolchain.toml");
    if !toolchain.exists() {
        if let Some(t) = store::newest_toolchain() {
            store::write(&toolchain, &format!("[toolchain]\nchannel = {t:?}\n"))?;
        }
    }
    report.push_str("\nPut `mod hatchlings;` in src/main.rs and write only the glue that connects them.\n");
    Ok(report)
}

fn saved_file() -> std::path::PathBuf {
    store::home().join("saved")
}

pub fn save(name: &str) -> Result<String> {
    let h = store::get(name)?;
    let mut list = saved_names();
    if !list.contains(&h.manifest.name) {
        list.push(h.manifest.name.clone());
    }
    store::write(&saved_file(), &list.join("\n"))?;
    Ok(format!("saved {}", h.manifest.name))
}

pub fn saved_names() -> Vec<String> {
    fs::read_to_string(saved_file()).unwrap_or_default().lines().map(String::from).collect()
}

pub fn saved() -> Result<String> {
    let names = saved_names();
    if names.is_empty() {
        return Ok("nothing saved yet".into());
    }
    names.iter().map(|n| store::get(n).map(|h| line(&h))).collect()
}
