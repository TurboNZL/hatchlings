//! Lenient dependencies. A module's pins say what it was tested with, not what
//! it must have: when two disagree, one version is chosen for both and accepted
//! only if everything still builds and passes its tests.
//!
//! The map key is the alias, the module name that code imports. Usually it is
//! the module's own name; a substitute from the same slot takes another's.
use std::collections::BTreeMap;
use std::fs;

use sha2::{Digest, Sha256};

use crate::store::{self, Hatchling, Result};

pub type Set = BTreeMap<String, Hatchling>;

pub fn module(alias: &str) -> String {
    alias.replace('-', "_")
}

/// Whether `newer` was published on top of `older`.
pub fn descends(newer: &str, older: &str) -> bool {
    let mut at = store::get_id(newer).ok().and_then(|h| h.parent);
    for _ in 0..1000 {
        match at {
            Some(id) if id == older => return true,
            Some(id) => at = store::get_id(&id).ok().and_then(|h| h.parent),
            None => break,
        }
    }
    false
}

/// `fixed` choices are never changed; `preferred` ones may move to a newer
/// version that something else was tested with.
pub fn resolve(fixed: Set, preferred: Set) -> Result<Set> {
    let mut set = preferred;
    set.extend(fixed.clone());
    loop {
        let pins: Vec<(String, String)> = set.values().flat_map(|h| h.pins.clone()).collect();
        let mut changed = false;
        for (alias, id) in &pins {
            let take = match set.get(alias) {
                None => true,
                Some(have) => !fixed.contains_key(alias) && have.id != *id && descends(id, &have.id),
            };
            if take {
                set.insert(alias.clone(), store::get_id(id)?);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    // Aliases where some module was tested against a different version.
    let mut disputed: Vec<(String, String)> = set
        .values()
        .flat_map(|h| h.pins.clone())
        .filter(|(alias, id)| set[alias].id != *id)
        .collect();
    disputed.sort();
    disputed.dedup();
    if disputed.is_empty() {
        return Ok(set);
    }
    let failure = match check(&set) {
        Ok(_) => return Ok(set),
        Err(e) => e,
    };
    for (alias, id) in &disputed {
        if !fixed.contains_key(alias) {
            let mut other = set.clone();
            other.insert(alias.clone(), store::get_id(id)?);
            if check(&other).is_ok() {
                return Ok(other);
            }
        }
    }
    let names: Vec<&str> = disputed.iter().map(|(a, _)| a.as_str()).collect();
    Err(format!("no single version of {} works for everything:\n{failure}", names.join(", ")))
}

fn parts(version: &str) -> Option<Vec<u64>> {
    version.split('.').map(|p| p.parse().ok()).collect()
}

/// The higher of two cargo version requirements, or `None` if cargo would
/// treat them as incompatible.
pub fn newer(a: &str, b: &str) -> Option<String> {
    if a == b {
        return Some(a.into());
    }
    let (x, y) = (parts(a)?, parts(b)?);
    // Compatibility is decided by everything up to the first non-zero number.
    let key = |v: &[u64]| v.iter().position(|&n| n != 0).map(|i| v[..=i].to_vec()).unwrap_or(v.to_vec());
    (key(&x) == key(&y)).then(|| if x >= y { a } else { b }.to_string())
}

/// One version of each outside library across the whole set.
pub fn crates(set: &Set) -> Result<BTreeMap<String, String>> {
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    for h in set.values() {
        for (name, version) in &h.manifest.crates {
            let chosen = match out.get(name) {
                None => version.clone(),
                Some(have) => newer(have, version).ok_or(format!("modules need both {name} {have} and {version}"))?,
            };
            out.insert(name.clone(), chosen);
        }
    }
    Ok(out)
}

/// Builds and tests the whole set in a scratch crate holding only the declared
/// dependencies, so a missing one fails here and not in someone's app.
pub fn check(set: &Set) -> Result<String> {
    let mut toml = String::from("[package]\nname = \"verify\"\nversion = \"0.0.0\"\nedition = \"2024\"\n[workspace]\n[dependencies]\n");
    for (name, version) in crates(set)? {
        toml.push_str(&format!("{name:?} = {version:?}\n"));
    }
    let mut hash = Sha256::new();
    for (alias, h) in set {
        hash.update(format!("{alias}={};", h.id));
    }
    let key: String = hash.finalize().iter().take(6).map(|b| format!("{b:02x}")).collect();
    let dir = store::home().join("verify").join(key);
    let _ = fs::remove_dir_all(dir.join("src"));
    store::write(&dir.join("Cargo.toml"), &toml)?;
    let mut lib = String::from("#![allow(dead_code)]\n");
    for (alias, h) in set {
        lib.push_str(&format!("pub mod {};\n", module(alias)));
        store::write(&dir.join("src").join(format!("{}.rs", module(alias))), &h.code)?;
    }
    store::write(&dir.join("src/lib.rs"), &lib)?;
    let out = store::cargo()
        .args(["test", "--quiet", "--lib"])
        .current_dir(&dir)
        .env("CARGO_TARGET_DIR", store::home().join("verify/target"))
        .output()
        .map_err(|e| format!("could not run cargo: {e}"))?;
    if !out.status.success() {
        return Err(format!("build or tests failed:\n{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)));
    }
    Ok(String::from_utf8_lossy(&out.stderr).into_owned())
}

/// The compiler warnings that point into one module's own file.
pub fn warnings(log: &str, alias: &str) -> String {
    let here = format!("--> src/{}.rs:", module(alias));
    log.split("\n\n").filter(|block| block.trim_start().starts_with("warning") && block.contains(&here)).collect::<Vec<_>>().join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_modules_own_warnings() {
        let log = "warning: old\n  --> src/pad_grid.rs:3:1\n\nwarning: theirs\n  --> src/theme.rs:1:1\n\nwarning: 2 warnings";
        assert_eq!(warnings(log, "pad-grid"), "warning: old\n  --> src/pad_grid.rs:3:1");
    }

    #[test]
    fn version_compatibility() {
        assert_eq!(newer("0.38", "0.38.1"), Some("0.38.1".into()));
        assert_eq!(newer("1.2", "1.10"), Some("1.10".into()));
        assert_eq!(newer("0.37", "0.38"), None);
        assert_eq!(newer("1", "2"), None);
    }
}
