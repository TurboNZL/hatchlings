//! The module store. A hatchling is immutable and named by the hash of its
//! manifest, code and dependencies; `names/<name>` points at the newest one.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::resolve::resolve;

pub type Result<T> = std::result::Result<T, String>;

#[derive(Serialize, Deserialize, Clone)]
pub struct Manifest {
    pub name: String,
    pub slot: String,
    pub set: String,
    pub summary: String,
    pub needs: Vec<String>,
    pub usage: String,
    #[serde(default)]
    pub crates: BTreeMap<String, String>,
    /// Who must be credited. Unset means 0BSD (no credit needed), set means MIT.
    /// Left out when unset so that existing ids do not change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credit: Option<String>,
}

impl Manifest {
    pub fn license(&self) -> &'static str {
        if self.credit.is_some() { "MIT" } else { "0BSD" }
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Hatchling {
    pub id: String,
    pub manifest: Manifest,
    /// Dependency name to the exact id it was tested against.
    pub pins: BTreeMap<String, String>,
    pub parent: Option<String>,
    pub touches: Vec<String>,
    pub tests: usize,
    pub code: String,
}

impl Hatchling {
    /// The Rust module name.
    pub fn module(&self) -> String {
        self.manifest.name.replace('-', "_")
    }
}

pub fn home() -> PathBuf {
    env::var_os("HATCH_HOME").map(PathBuf::from).unwrap_or_else(|| {
        Path::new(&env::var_os("HOME").unwrap_or_default()).join(".local/share/hatchlings")
    })
}

fn io<T>(r: std::io::Result<T>, what: &Path) -> Result<T> {
    r.map_err(|e| format!("{}: {e}", what.display()))
}

pub fn write(path: &Path, text: &str) -> Result<()> {
    if let Some(dir) = path.parent() {
        io(fs::create_dir_all(dir), dir)?;
    }
    // Leave unchanged files alone so cargo does not rebuild them.
    if fs::read_to_string(path).is_ok_and(|old| old == text) {
        return Ok(());
    }
    io(fs::write(path, text), path)
}

pub fn read(path: &Path) -> Result<String> {
    io(fs::read_to_string(path), path)
}

pub fn safe_name(name: &str) -> Result<()> {
    let ok = !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if ok { Ok(()) } else { Err(format!("bad hatchling name {name:?}")) }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The id covers everything that cannot be worked out again from the code.
fn identify(manifest: &Manifest, pins: &BTreeMap<String, String>, parent: &Option<String>, code: &str) -> Result<String> {
    let bytes = serde_json::to_vec(&(manifest, pins, parent, code)).map_err(|e| e.to_string())?;
    Ok(hex(&Sha256::digest(bytes)))
}

/// Refuses a module whose contents do not match the id it was asked for by, so
/// it does not matter who served the file.
fn checked(mut h: Hatchling, id: &str) -> Result<Hatchling> {
    validate(&h.manifest)?;
    for name in h.pins.keys() {
        safe_name(name)?;
    }
    let matches = if id.len() == SHORT {
        // Made before ids were full length; only ever in a local store.
        let bytes = serde_json::to_vec(&(&h.manifest, &h.pins, &h.code)).map_err(|e| e.to_string())?;
        hex(&Sha256::digest(bytes)).starts_with(id)
    } else {
        identify(&h.manifest, &h.pins, &h.parent, &h.code)? == id
    };
    if !matches || h.id != id {
        return Err(format!("{id} has been altered: its contents do not match its id"));
    }
    // Never take these on trust.
    h.touches = touches(&h.code);
    h.tests = h.code.matches("#[test]").count();
    Ok(h)
}

/// Names end up in file paths and crate entries in cargo's arguments, and both
/// can come from strangers.
fn validate(m: &Manifest) -> Result<()> {
    safe_name(&m.name)?;
    for name in &m.needs {
        safe_name(name)?;
    }
    for (name, version) in &m.crates {
        let word = |s: &str, extra: &str| s.starts_with(|c: char| c.is_ascii_alphanumeric()) && s.chars().all(|c| c.is_ascii_alphanumeric() || extra.contains(c));
        if !word(name, "-_") || !word(version, ".-+") {
            return Err(format!("bad dependency {name:?} = {version:?}"));
        }
    }
    Ok(())
}

/// A module file from somewhere else, accepted only with its full id.
pub fn parse(json: &str, id: &str) -> Result<Hatchling> {
    if id.len() != 64 || !id.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("{id} is not a full id"));
    }
    checked(serde_json::from_str(json).map_err(|e| e.to_string())?, id)
}

pub fn get_id(id: &str) -> Result<Hatchling> {
    if id.len() < SHORT || !id.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("bad id {id:?}"));
    }
    let store = home().join("store");
    let mut file = store.join(format!("{id}.json"));
    // A shortened id, as search shows it, is fine if only one module has it.
    if !file.exists() {
        let found: Vec<PathBuf> = io(fs::read_dir(&store), &store)?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(id)))
            .collect();
        match found.as_slice() {
            [only] => file = only.clone(),
            _ => return Err(format!("no single module has the id {id}")),
        }
    }
    let full = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let h: Hatchling = serde_json::from_str(&read(&file)?).map_err(|e| e.to_string())?;
    checked(h, &full)
}

const SHORT: usize = 16;

/// Newest hatchling by name, or an exact one by id.
pub fn get(reference: &str) -> Result<Hatchling> {
    let pointer = home().join("names").join(reference);
    if safe_name(reference).is_ok() && pointer.exists() {
        return get_id(read(&pointer)?.trim());
    }
    get_id(reference).map_err(|_| format!("no hatchling called {reference:?}; try `hatch search`"))
}

pub fn all() -> Result<Vec<Hatchling>> {
    let dir = home().join("names");
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut names: Vec<String> = io(fs::read_dir(&dir), &dir)?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names.iter().map(|n| get(n)).collect()
}

/// What the code can reach, read from the source rather than declared by the
/// author. A text scan: it informs a reviewer and is not a sandbox.
pub fn touches(code: &str) -> Vec<String> {
    let checks: [(&str, &[&str]); 7] = [
        ("network", &["std::net", "reqwest", "TcpStream", "UdpSocket", "ureq", "hyper::"]),
        ("files", &["std::fs", "fs::", "File::open", "File::create", "OpenOptions"]),
        ("processes", &["std::process", "Command::new"]),
        ("environment", &["std::env", "env::var"]),
        ("audio output", &["rodio::", "cpal::"]),
        ("dropped files", &["dropped_files"]),
        ("unknown (unsafe/foreign code)", &["unsafe ", "unsafe{", "extern \"", "include!", "include_bytes!"]),
    ];
    checks.iter().filter(|(_, pats)| pats.iter().any(|p| code.contains(p))).map(|(n, _)| n.to_string()).collect()
}

/// A cargo command that still works when rustup has no default toolchain.
pub fn cargo() -> Command {
    let mut c = Command::new("cargo");
    if env::var_os("RUSTUP_TOOLCHAIN").is_none() {
        if let Some(t) = newest_toolchain() {
            c.env("RUSTUP_TOOLCHAIN", t);
        }
    }
    c
}

pub fn newest_toolchain() -> Option<String> {
    let out = Command::new("rustup").args(["toolchain", "list"]).output().ok()?;
    let version = |s: &str| -> Option<Vec<u32>> { s.split('-').next()?.split('.').map(|p| p.parse().ok()).collect() };
    String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .filter_map(|t| Some((version(t)?, t.split('-').next()?.to_string())))
        .max()
        .map(|(_, t)| t)
}

/// Source with comment lines and whitespace removed, so reformatting or
/// re-commenting a module does not make it a different one.
pub fn normalised(code: &str) -> String {
    code.lines()
        .map(str::trim)
        .filter(|l| !l.starts_with("//"))
        .flat_map(|l| l.chars().filter(|c| !c.is_whitespace()))
        .collect()
}

/// Whether this is a version `newest` grew out of, ignoring pins.
fn superseded(newest: &Hatchling, manifest: &Manifest, code: &str) -> bool {
    let wanted = serde_json::to_value((manifest, code)).ok();
    let mut next = newest.parent.clone();
    while let Some(h) = next.and_then(|id| get_id(&id).ok()) {
        if serde_json::to_value((&h.manifest, &h.code)).ok() == wanted {
            return true;
        }
        next = h.parent;
    }
    false
}

/// Publishes the module in `dir` (hatchling.toml + <name>.rs). An update that
/// takes away something the last version offered needs `breaking`.
pub fn publish(dir: &Path, breaking: bool) -> Result<Hatchling> {
    let manifest: Manifest = toml::from_str(&read(&dir.join("hatchling.toml"))?).map_err(|e| e.to_string())?;
    validate(&manifest)?;
    let code = read(&dir.join(format!("{}.rs", manifest.name.replace('-', "_"))))?;
    if let Some(twin) = all()?.iter().find(|h| h.manifest.name != manifest.name && normalised(&h.code) == normalised(&code)) {
        return Err(format!("{} is the same code as {} ({}); use that one", manifest.name, twin.manifest.name, twin.id));
    }
    let mut pins = BTreeMap::new();
    let mut roots = BTreeMap::new();
    for n in &manifest.needs {
        let h = get(n)?;
        pins.insert(n.clone(), h.id.clone());
        roots.insert(n.clone(), h);
    }

    let pointer = home().join("names").join(&manifest.name);
    let previous = fs::read_to_string(&pointer).ok().map(|s| s.trim().to_string());
    if let Some(old) = previous.as_deref().and_then(|id| get_id(id).ok()) {
        if old.manifest.slot != manifest.slot {
            return Err(format!("{} already fills {}; use a new name for {}", manifest.name, old.manifest.slot, manifest.slot));
        }
        let same = serde_json::to_value((&old.manifest, &old.pins, &old.code)).ok() == serde_json::to_value((&manifest, &pins, &code)).ok();
        if same && old.id.len() > SHORT {
            return Ok(old);
        }
        let lost = if breaking { Vec::new() } else { crate::api::lost(&old.code, &code)? };
        if !lost.is_empty() {
            // Installing an older copy again must not undo a newer one.
            if superseded(&old, &manifest, &code) {
                return Ok(old);
            }
            return Err(format!(
                "{} was not published: apps using the current version would break.\n{}\nKeep these as they were and add new things beside them. Only if the user wants them gone, publish with breaking set (--breaking).",
                manifest.name,
                lost.join("\n")
            ));
        }
    }
    let id = identify(&manifest, &pins, &previous, &code)?;
    let h = Hatchling { id: id.clone(), touches: touches(&code), tests: code.matches("#[test]").count(), parent: previous, manifest, pins, code };
    let mut set = resolve(BTreeMap::new(), roots)?;
    set.insert(h.manifest.name.clone(), h.clone());
    let warnings = crate::resolve::warnings(&crate::resolve::check(&set)?, &h.manifest.name);
    // Refused rather than stored, so fixing them does not leave two versions.
    if !warnings.is_empty() {
        return Err(format!("{} was not published; fix these warnings first:\n{warnings}", h.manifest.name));
    }
    let stored = home().join("store").join(format!("{id}.json"));
    if !stored.exists() {
        write(&stored, &serde_json::to_string_pretty(&h).map_err(|e| e.to_string())?)?;
    }
    write(&pointer, &id)?;
    Ok(h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn altered_contents_are_refused() {
        let manifest: Manifest = toml::from_str("name='a'\nslot='s'\nset='t'\nsummary='x'\nneeds=[]\nusage='u'").unwrap();
        let pins = BTreeMap::new();
        let id = identify(&manifest, &pins, &None, "fn a() {}").unwrap();
        let mut h = Hatchling { id: id.clone(), manifest, pins, parent: None, touches: vec![], tests: 9, code: "fn a() {}".into() };
        assert_eq!(checked(h.clone(), &id).unwrap().tests, 0);
        h.code.push(' ');
        assert!(checked(h, &id).is_err());
    }

    #[test]
    fn hostile_names_are_refused() {
        let base = "slot='s'\nset='t'\nsummary='x'\nneeds=[]\nusage='u'\n";
        let bad = |extra: &str| validate(&toml::from_str(&format!("{base}{extra}")).unwrap()).is_err();
        assert!(bad("name='../x'"));
        assert!(bad("name='a'\n[crates]\n\"--git\" = \"1\""));
        assert!(bad("name='a'\n[crates]\nserde = \"1 --path /\""));
        assert!(!bad("name='a'\n[crates]\nserde = \"1.0\""));
    }
}
