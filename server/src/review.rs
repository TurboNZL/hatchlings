//! Random peer review. This is the rule set a server would run; nothing here
//! talks to a network. `hatch simulate-review` shows what it does and does not stop.
//! Only the tests and the simulation use these rules until a server exists.
#![allow(dead_code)]
use sha2::{Digest, Sha256};

pub const PANEL: usize = 3;
/// Below this many eligible reviewers a panel is too predictable.
pub const MIN_POOL: usize = 20;
pub const MIN_ACCOUNT_AGE_DAYS: u32 = 30;

pub struct Reviewer {
    pub id: String,
    pub opted_in: bool,
    pub account_age_days: u32,
}

#[derive(Debug, PartialEq)]
pub enum Verdict {
    Approved,
    Rejected,
    NeedsHuman(&'static str),
}

/// Who reviews this. Decided by a server secret and the code itself, so the
/// submitter cannot predict it, and resubmitting the same code (even
/// reformatted) draws the same panel rather than a fresh roll.
pub fn panel<'a>(secret: &[u8], normalised_code: &str, author: &str, pool: &'a [Reviewer]) -> Option<Vec<&'a Reviewer>> {
    let mut ranked: Vec<([u8; 32], &Reviewer)> = pool
        .iter()
        .filter(|r| r.opted_in && r.id != author && r.account_age_days >= MIN_ACCOUNT_AGE_DAYS)
        .map(|r| {
            let mut h = Sha256::new();
            for field in [secret, normalised_code.as_bytes(), r.id.as_bytes()] {
                h.update((field.len() as u64).to_le_bytes());
                h.update(field);
            }
            (h.finalize().into(), r)
        })
        .collect();
    if ranked.len() < MIN_POOL {
        return None;
    }
    ranked.sort_by_key(|(rank, _)| *rank);
    Some(ranked.into_iter().take(PANEL).map(|(_, r)| r).collect())
}

/// `sensitive`: the module touches files, the network, processes or unsafe code.
pub fn verdict(votes: &[bool], sensitive: bool) -> Verdict {
    if votes.len() < PANEL {
        return Verdict::NeedsHuman("not enough reviews");
    }
    if votes.iter().all(|v| !v) {
        Verdict::Rejected
    } else if !votes.iter().all(|v| *v) {
        Verdict::NeedsHuman("reviewers disagree")
    } else if sensitive {
        Verdict::NeedsHuman("sensitive access")
    } else {
        Verdict::Approved
    }
}

/// Exact odds that a whole panel is drawn from the attacker's accounts. Rare
/// events are the point here, so this is calculated rather than sampled.
fn capture_odds(pool: usize, bad: usize) -> f64 {
    (0..PANEL).map(|i| bad.saturating_sub(i) as f64 / (pool - i) as f64).product()
}

pub fn simulate() -> String {
    const POOL: usize = 1000;
    let mut out = format!("{POOL} reviewers, panels of {PANEL}, all must agree. The attacker changes the code each try.\n\n");
    out.push_str("bad accounts   one try passes   100 tries   1000 tries\n");
    for percent in [5, 10, 30] {
        let p = capture_odds(POOL, POOL * percent / 100);
        let after = |n: i32| (1.0 - (1.0 - p).powi(n)) * 100.0;
        out.push_str(&format!("{percent:>11}%   {:>13.3}%   {:>8.1}%   {:>9.1}%\n", p * 100.0, after(100), after(1000)));
    }
    out.push_str("\nSo random choice is not enough by itself: submissions must be limited per account,\nand a rejection has to cost the submitter something.");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pool(n: usize) -> Vec<Reviewer> {
        (0..n).map(|i| Reviewer { id: format!("u{i}"), opted_in: true, account_age_days: 90 }).collect()
    }

    fn ids(p: Option<Vec<&Reviewer>>) -> Vec<String> {
        p.unwrap().iter().map(|r| r.id.clone()).collect()
    }

    #[test]
    fn same_code_same_panel_and_never_the_author() {
        let p = pool(50);
        let first = ids(panel(b"s", "code", "u1", &p));
        assert_eq!(first, ids(panel(b"s", "code", "u1", &p)));
        for i in 0..200 {
            assert!(!ids(panel(b"s", &format!("c{i}"), "u1", &p)).contains(&"u1".into()));
        }
    }

    #[test]
    fn new_accounts_and_small_pools_do_not_count() {
        let mut p = pool(25);
        p.iter_mut().take(10).for_each(|r| r.account_age_days = 1);
        assert!(panel(b"s", "code", "x", &p).is_none());
    }

    #[test]
    fn only_unanimous_and_harmless_passes_alone() {
        assert_eq!(verdict(&[true, true, true], false), Verdict::Approved);
        assert_eq!(verdict(&[false, false, false], false), Verdict::Rejected);
        assert!(matches!(verdict(&[true, true, false], false), Verdict::NeedsHuman(_)));
        assert!(matches!(verdict(&[true, true, true], true), Verdict::NeedsHuman(_)));
    }
}
