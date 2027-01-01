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

fn safe_name(name: &str) -> Result<()> {
    let ok = !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if ok { Ok(()) } else { Err(format!("bad hatchling name {name:?}")) }
}

pub fn get_id(id: &str) -> Result<Hatchling> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("bad id {id:?}"));
    }
    let h: Hatchling = serde_json::from_str(&read(&home().join("store").join(format!("{id}.json")))?)
        .map_err(|e| e.to_string())?;
    safe_name(&h.manifest.name)?;
    Ok(h)
}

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

/// Publishes the module in `dir` (hatchling.toml + <name>.rs).
pub fn publish(dir: &Path) -> Result<Hatchling> {
    let manifest: Manifest = toml::from_str(&read(&dir.join("hatchling.toml"))?).map_err(|e| e.to_string())?;
    safe_name(&manifest.name)?;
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

    let mut hash = Sha256::new();
    hash.update(serde_json::to_vec(&(&manifest, &pins, &code)).map_err(|e| e.to_string())?);
    let id: String = hash.finalize().iter().take(8).map(|b| format!("{b:02x}")).collect();

    let pointer = home().join("names").join(&manifest.name);
    let previous = fs::read_to_string(&pointer).ok().map(|s| s.trim().to_string());
    if previous.as_deref() == Some(id.as_str()) {
        return get_id(&id);
    }
    let h = Hatchling { id: id.clone(), touches: touches(&code), tests: code.matches("#[test]").count(), parent: previous, manifest, pins, code };
    let mut set = resolve(BTreeMap::new(), roots)?;
    set.insert(h.manifest.name.clone(), h.clone());
    crate::resolve::check(&set)?;
    let stored = home().join("store").join(format!("{id}.json"));
    if !stored.exists() {
        write(&stored, &serde_json::to_string_pretty(&h).map_err(|e| e.to_string())?)?;
    }
    write(&pointer, &id)?;
    Ok(h)
}
