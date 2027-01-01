//! Sharing through a git repository. Its `registry/` folder has the same layout
//! as the local store, so there is no server: `sync` copies it here and search
//! runs on this machine, and `submit` proposes new modules as a pull request.
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

use crate::resolve;
use crate::store::{self, Hatchling, Result};

const DEFAULT: &str = "https://github.com/TurboNZL/hatchlings.git";

fn run(program: &str, args: &[&str], dir: &Path) -> Result<String> {
    let out = Command::new(program).args(args).current_dir(dir).output().map_err(|e| format!("could not run {program}: {e}"))?;
    if !out.status.success() {
        return Err(format!("{program} {} failed: {}", args.join(" "), String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// A clean copy of the remote's main branch. It is only a cache.
fn clone() -> Result<PathBuf> {
    let url = env::var("HATCH_REMOTE").unwrap_or_else(|_| DEFAULT.into());
    let dir = store::home().join("remote");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(store::home()).map_err(|e| e.to_string())?;
    run("git", &["clone", "--quiet", "--depth", "1", "--", &url, "remote"], &store::home())?;
    Ok(dir)
}

fn entries(dir: &Path) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    all.sort();
    all
}

/// Brings a registry folder into the local store. Returns how many modules are
/// new, and the names where local work was kept instead.
pub fn import(registry: &Path) -> Result<(usize, Vec<String>)> {
    let mut added = 0;
    for file in entries(&registry.join("store")) {
        let id = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        // Check every file before it gets anywhere near the store.
        let h = store::parse(&store::read(&file)?, &id)?;
        let to = store::home().join("store").join(format!("{}.json", h.id));
        if !to.exists() {
            store::write(&to, &store::read(&file)?)?;
            added += 1;
        }
    }
    let mut kept = Vec::new();
    for pointer in entries(&registry.join("names")) {
        let name = pointer.file_name().unwrap_or_default().to_string_lossy().into_owned();
        store::safe_name(&name)?;
        let theirs = store::get_id(store::read(&pointer)?.trim())?;
        if theirs.manifest.name != name {
            return Err(format!("registry entry {name} points at {}", theirs.manifest.name));
        }
        let local = store::home().join("names").join(&name);
        let mine = fs::read_to_string(&local).ok().and_then(|id| store::get_id(id.trim()).ok());
        let take = match &mine {
            None => true,
            Some(m) => resolve::descends(&theirs.id, &m.id) || m.code == theirs.code,
        };
        if take {
            store::write(&local, &theirs.id)?;
        } else if mine.is_some_and(|m| !resolve::descends(&m.id, &theirs.id)) {
            kept.push(name);
        }
    }
    Ok((added, kept))
}

pub fn sync() -> Result<String> {
    let (added, kept) = import(&clone()?.join("registry"))?;
    let mut report = format!("synced: {added} new modules");
    if !kept.is_empty() {
        report.push_str(&format!("\nkept your own version of: {}", kept.join(", ")));
    }
    Ok(report)
}

/// Writes the named modules, and everything they are pinned to, into a registry folder.
pub fn export(names: &[String], registry: &Path) -> Result<Vec<Hatchling>> {
    let mut queue: Vec<Hatchling> = names.iter().map(|n| store::get(n)).collect::<Result<_>>()?;
    let heads: BTreeSet<String> = queue.iter().map(|h| h.id.clone()).collect();
    let mut written = Vec::new();
    while let Some(h) = queue.pop() {
        if h.id.len() != 64 {
            return Err(format!("{} has an old short id; publish it again first", h.manifest.name));
        }
        if heads.contains(&h.id) {
            store::write(&registry.join("names").join(&h.manifest.name), &h.id)?;
        }
        let file = registry.join("store").join(format!("{}.json", h.id));
        if file.exists() {
            continue;
        }
        store::write(&file, &store::read(&store::home().join("store").join(format!("{}.json", h.id)))?)?;
        for id in h.pins.values() {
            queue.push(store::get_id(id)?);
        }
        written.push(h);
    }
    Ok(written)
}

/// Pushes the modules to a new branch and opens a pull request for them.
pub fn submit(names: &[String]) -> Result<String> {
    let dir = clone()?;
    let written = export(names, &dir.join("registry"))?;
    if written.is_empty() {
        return Ok("the registry already has all of that".into());
    }
    let branch = format!("submit-{}-{}", written[0].manifest.name, &written[0].id[..8]);
    let title = format!("Add {}", written.iter().map(|h| h.manifest.name.as_str()).collect::<Vec<_>>().join(", "));
    run("git", &["checkout", "--quiet", "-b", &branch], &dir)?;
    run("git", &["add", "registry"], &dir)?;
    run("git", &["commit", "--quiet", "-m", &title], &dir)?;
    run("git", &["push", "--quiet", "origin", &branch], &dir)?;
    let body = "Submitted with `hatch submit`. Not reviewed.";
    match run("gh", &["pr", "create", "--head", &branch, "--title", &title, "--body", body], &dir) {
        Ok(url) => Ok(format!("opened {url}")),
        Err(e) => Ok(format!("pushed branch {branch}, but no pull request was opened: {e}")),
    }
}

/// What the registry's own checks run: every file matches its id, and every
/// named module builds and passes its tests with what it is pinned to.
pub fn verify(registry: &Path) -> Result<String> {
    let (_, kept) = import(registry)?;
    if !kept.is_empty() {
        return Err(format!("run this with an empty HATCH_HOME; it already has {}", kept.join(", ")));
    }
    let mut report = String::new();
    for pointer in entries(&registry.join("names")) {
        let h = store::get_id(store::read(&pointer)?.trim())?;
        let name = h.manifest.name.clone();
        let set = resolve::resolve([(name.clone(), h)].into(), Default::default())?;
        resolve::check(&set)?;
        report.push_str(&format!("ok {name}\n"));
    }
    Ok(report)
}
