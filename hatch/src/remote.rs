//! Sharing through a git repository. Each module in its `registry/` folder is a
//! plain `.rs` file beside a `hatchling.toml`, so people can review it. There is
//! no server: `sync` copies it here and search
//! runs on this machine, and `submit` proposes new modules as a pull request.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

use serde::{Deserialize, Serialize};

use crate::resolve;
use crate::store::{self, Hatchling, Manifest, Result};

const DEFAULT: &str = "https://github.com/TurboNZL/hatchlings.git";

fn run(program: &str, args: &[&str], dir: &Path) -> Result<String> {
    let out = Command::new(program).args(args).current_dir(dir).output().map_err(|e| format!("could not run {program}: {e}"))?;
    if !out.status.success() {
        return Err(format!("{program} {} failed: {}", args.join(" "), String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn remote_url() -> String {
    env::var("HATCH_REMOTE").unwrap_or_else(|_| DEFAULT.into())
}

/// `owner/repo`, when the remote is on GitHub.
fn github(url: &str) -> Option<&str> {
    let path = url.strip_prefix("https://github.com/").or_else(|| url.strip_prefix("git@github.com:"))?;
    Some(path.trim_end_matches('/').trim_end_matches(".git"))
}

/// A clean copy of the remote's main branch. It is only a cache. Only `sync`
/// can make do without history: a shallow clone cannot always push to a fork.
fn clone(shallow: bool) -> Result<PathBuf> {
    let url = remote_url();
    let dir = store::home().join("remote");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(store::home()).map_err(|e| e.to_string())?;
    let mut args = vec!["clone", "--quiet"];
    if shallow {
        args.extend(["--depth", "1"]);
    }
    args.extend(["--", &url, "remote"]);
    run("git", &args, &store::home())?;
    Ok(dir)
}

fn entries(dir: &Path) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    all.sort();
    all
}

/// What sits beside the code. `touches` and `tests` are worked out on loading,
/// so they are not stored where someone could claim otherwise.
#[derive(Serialize, Deserialize)]
struct Record {
    #[serde(skip_serializing_if = "Option::is_none")]
    parent: Option<String>,
    pins: BTreeMap<String, String>,
    manifest: Manifest,
}

fn read_module(folder: &Path, id: &str) -> Result<Hatchling> {
    let record: Record = toml::from_str(&store::read(&folder.join("hatchling.toml"))?).map_err(|e| format!("{id}: {e}"))?;
    store::safe_name(&record.manifest.name)?;
    let code = store::read(&folder.join(format!("{}.rs", resolve::module(&record.manifest.name))))?;
    let Record { parent, pins, manifest } = record;
    let h = Hatchling { id: id.into(), manifest, pins, parent, touches: Vec::new(), tests: 0, code };
    // The same check as for any file from elsewhere: contents must match the id.
    store::parse(&serde_json::to_string(&h).map_err(|e| e.to_string())?, id)
}

fn write_module(folder: &Path, h: &Hatchling) -> Result<()> {
    let record = Record { parent: h.parent.clone(), pins: h.pins.clone(), manifest: h.manifest.clone() };
    store::write(&folder.join("hatchling.toml"), &toml::to_string_pretty(&record).map_err(|e| e.to_string())?)?;
    store::write(&folder.join(format!("{}.rs", h.module())), &h.code)
}

/// Brings a registry folder into the local store. Returns how many modules are
/// new, and the names where local work was kept instead.
pub fn import(registry: &Path) -> Result<(usize, Vec<String>)> {
    let mut added = 0;
    for folder in entries(&registry.join("store")) {
        let id = folder.file_name().unwrap_or_default().to_string_lossy().into_owned();
        // Check every module before it gets anywhere near the store.
        let h = read_module(&folder, &id)?;
        let to = store::home().join("store").join(format!("{}.json", h.id));
        if !to.exists() {
            store::write(&to, &serde_json::to_string_pretty(&h).map_err(|e| e.to_string())?)?;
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
    let (added, kept) = import(&clone(true)?.join("registry"))?;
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
        let folder = registry.join("store").join(&h.id);
        if folder.exists() {
            continue;
        }
        write_module(&folder, &h)?;
        for id in h.pins.values() {
            queue.push(store::get_id(id)?);
        }
        written.push(h);
    }
    Ok(written)
}

/// Where branches go, and whether pull requests may merge themselves.
struct Target {
    push_to: String,
    /// The fork's owner, when there is no write access to the remote.
    fork: Option<String>,
    auto_merge: bool,
}

fn target(dir: &Path) -> Result<Target> {
    let url = remote_url();
    let mut target = Target { push_to: "origin".into(), fork: None, auto_merge: false };
    let Some(slug) = github(&url) else { return Ok(target) };
    let repo = format!("repos/{slug}");
    if run("gh", &["api", &repo, "--jq", ".permissions.push"], dir)? == "true" {
        // Without a required check, "merge when ready" would merge at once.
        let checks = run("gh", &["api", &format!("{repo}/branches/main"), "--jq", ".protection.required_status_checks.contexts[]?"], dir)?;
        target.auto_merge = checks.lines().any(|c| c == "verify");
    } else {
        run("gh", &["repo", "fork", slug, "--clone=false"], dir)?;
        let me = run("gh", &["api", "user", "--jq", ".login"], dir)?;
        let name = slug.rsplit('/').next().unwrap_or(slug);
        target.push_to = format!("https://github.com/{me}/{name}.git");
        target.fork = Some(me);
    }
    Ok(target)
}

/// The modules that each need a pull request: those named, and any newer
/// dependency of theirs that the registry does not have.
fn proposals(names: &[String], dir: &Path) -> Result<Vec<String>> {
    let written = export(names, &dir.join("registry"))?;
    let mut all: BTreeSet<String> = names.iter().map(|n| store::get(n).map(|h| h.manifest.name)).collect::<Result<_>>()?;
    for h in &written {
        if store::get(&h.manifest.name)?.id == h.id {
            all.insert(h.manifest.name.clone());
        }
    }
    run("git", &["reset", "--quiet"], dir)?;
    run("git", &["checkout", "--quiet", "--", "."], dir)?;
    run("git", &["clean", "--quiet", "-fd", "registry"], dir)?;
    Ok(all.into_iter().collect())
}

/// One module, on its own branch from main. `None` if main already has it.
fn propose(name: &str, dir: &Path, base: &str, target: &Target) -> Result<Option<String>> {
    run("git", &["checkout", "--quiet", "--force", "--detach", base], dir)?;
    let head = store::get(name)?;
    let update = dir.join("registry/names").join(name).exists();
    let mut written = export(&[name.to_string()], &dir.join("registry"))?;
    if run("git", &["status", "--porcelain", "registry"], dir)?.is_empty() {
        return Ok(None);
    }
    if written.is_empty() {
        written.push(head.clone());
    }
    let branch = format!("submit-{name}-{}", &head.id[..8]);
    let title = format!("{} {name}", if update { "Update" } else { "Add" });
    run("git", &["checkout", "--quiet", "-B", &branch], dir)?;
    run("git", &["add", "registry"], dir)?;
    run("git", &["commit", "--quiet", "-m", &title], dir)?;
    run("git", &["push", "--quiet", &target.push_to, &branch], dir)?;
    let mut body = String::from("Submitted with `hatch submit`. Not reviewed.\n");
    for h in &written {
        let touches = if h.touches.is_empty() { "nothing outside itself".into() } else { h.touches.join(", ") };
        let code = format!("registry/store/{}/{}.rs", h.id, h.module());
        body.push_str(&format!("\n### {}\n{}\n\n- Code: `{code}`\n- Touches: {touches}\n- Tests: {}\n- Licence: {}\n", h.manifest.name, h.manifest.summary, h.tests, h.manifest.license()));
    }
    let from = match &target.fork {
        Some(owner) => format!("{owner}:{branch}"),
        None => branch.clone(),
    };
    let url = remote_url();
    let mut args = vec!["pr", "create", "--base", "main", "--head", &from, "--title", &title, "--body", &body];
    if let Some(slug) = github(&url) {
        args.extend(["--repo", slug]);
    }
    let pr = match run("gh", &args, dir) {
        Ok(pr) => pr,
        Err(e) => return Ok(Some(format!("pushed branch {branch}, but no pull request was opened: {e}"))),
    };
    if !target.auto_merge {
        return Ok(Some(format!("opened {pr}; waiting for a maintainer to merge it")));
    }
    Ok(Some(match run("gh", &["pr", "merge", &pr, "--auto", "--squash"], dir) {
        Ok(_) => format!("opened {pr}; it merges itself if the checks pass"),
        Err(e) => format!("opened {pr}, but it will not merge itself: {e}"),
    }))
}

/// Opens a pull request for each module the registry does not have yet.
pub fn submit(names: &[String]) -> Result<String> {
    let dir = clone(false)?;
    let base = run("git", &["rev-parse", "HEAD"], &dir)?;
    let all = proposals(names, &dir)?;
    let target = target(&dir)?;
    let mut report = Vec::new();
    for name in &all {
        match propose(name, &dir, &base, &target) {
            Ok(Some(line)) => report.push(format!("{name}: {line}")),
            Ok(None) => report.push(format!("{name}: the registry already has it")),
            Err(e) => report.push(format!("{name}: {e}")),
        }
    }
    Ok(report.join("\n"))
}

/// Whether a word looks like an address or a secret key.
fn private_word(word: &str) -> bool {
    let email = word.split_once('@').is_some_and(|(user, host)| !user.is_empty() && host.contains('.'));
    let key = ["ghp_", "github_pat_", "sk-", "AKIA"].iter().any(|p| word.starts_with(p)) && word.len() >= 20;
    email || key
}

/// Lines that may hold something private. A hint for the reader, not a guarantee.
fn private_lines(file: &str, text: &str) -> Vec<String> {
    let paths = ["/home/", "/Users/", "\\Users\\", "PRIVATE KEY"];
    text.lines()
        .enumerate()
        .filter(|(_, line)| {
            let mut words = line.split(|c: char| !(c.is_alphanumeric() || "_-.@+".contains(c)));
            paths.iter().any(|p| line.contains(p)) || words.any(private_word)
        })
        .map(|(n, line)| format!("{file}:{}: {}", n + 1, line.trim()))
        .collect()
}

/// The warning an agent gets before anything is published.
pub fn warning(names: &[String]) -> Result<String> {
    let mut queue: Vec<Hatchling> = names.iter().map(|n| store::get(n)).collect::<Result<_>>()?;
    let mut seen = BTreeSet::new();
    let mut found = Vec::new();
    while let Some(h) = queue.pop() {
        if !seen.insert(h.id.clone()) {
            continue;
        }
        found.extend(private_lines(&format!("{}.rs", h.module()), &h.code));
        let manifest = toml::to_string_pretty(&h.manifest).map_err(|e| e.to_string())?;
        found.extend(private_lines(&format!("{} hatchling.toml", h.manifest.name), &manifest));
        for id in h.pins.values() {
            queue.push(store::get_id(id)?);
        }
    }
    let flagged = if found.is_empty() {
        "A simple scan found no paths, email addresses or keys, but it misses a lot.".to_string()
    } else {
        format!("These lines look private:\n  {}", found.join("\n  "))
    };
    Ok(format!(
        "NOTHING HAS BEEN SUBMITTED YET.\n\nsubmit publishes {} and any new dependencies to a PUBLIC repository under the user's GitHub account. It cannot be taken back, and nobody has to read it before it is merged.\n\nBefore going on:\n1. Read the source with show. Look for file paths, names, email addresses, keys, private project details, and code copied from somewhere whose licence does not allow this.\n2. Tell the user what will be published and get their yes.\n\n{flagged}\n\nThen call submit again with the same names and confirmed: true.",
        names.join(", ")
    ))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_lines_are_flagged() {
        let code = "let a = \"/home/sam/x\";\n// sam@example.org\nlet k = \"ghp_0123456789abcdefghij\";\nlet task = \"risk-free\";";
        assert_eq!(private_lines("m.rs", code).len(), 3);
    }
}
