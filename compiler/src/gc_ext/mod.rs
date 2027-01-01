mod overlay;

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Profile {
    Default,
    Certus,
}

pub(crate) const ALLOWED: &str = "default, certus";
pub(crate) const CARDON_OFF: u64 = 2552;

struct Module {
    text: &'static str,
}

const CERTUS: &[Module] = &[
    Module { text: include_str!("../../../lib/gc/ext/certus.fi") },
    Module { text: include_str!("../../../lib/gc/ext/chunkcache.fi") },
    Module { text: include_str!("../../../lib/gc/ext/cards.fi") },
    Module { text: include_str!("../../../lib/gc/ext/genstats.fi") },
    Module { text: include_str!("../../../lib/gc/ext/par.fi") },
    Module { text: include_str!("../../../lib/gc/ext/conc.fi") },
    Module { text: include_str!("../../../lib/gc/ext/sweep.fi") },
];

static PROFILE: AtomicU8 = AtomicU8::new(0);
static CARDS: AtomicBool = AtomicBool::new(false);

pub(crate) fn parse(v: &str) -> Option<Profile> {
    match v {
        "default" => Some(Profile::Default),
        "certus" => Some(Profile::Certus),
        _ => None,
    }
}

pub(crate) fn set_profile(p: Profile) {
    PROFILE.store(p as u8, Ordering::Relaxed);
}

pub(crate) fn profile() -> Profile {
    match PROFILE.load(Ordering::Relaxed) {
        1 => Profile::Certus,
        _ => Profile::Default,
    }
}

pub(crate) fn active() -> bool {
    profile() != Profile::Default
}

pub(crate) fn set_cards(on: bool) {
    CARDS.store(on, Ordering::Relaxed);
    if on {
        set_profile(Profile::Certus);
    }
}

pub(crate) fn cards() -> bool {
    CARDS.load(Ordering::Relaxed)
}

pub(crate) fn apply_env() -> Result<(), String> {
    match std::env::var("FIRNC_GC_RUNTIME") {
        Ok(v) if !v.is_empty() => match parse(&v) {
            Some(p) => {
                set_profile(p);
                Ok(())
            }
            None => Err(format!("unknown FIRNC_GC_RUNTIME value '{}' (allowed: {})", v, ALLOWED)),
        },
        _ => Ok(()),
    }
}

fn modules() -> &'static [Module] {
    match profile() {
        Profile::Default => &[],
        Profile::Certus => CERTUS,
    }
}

pub(crate) fn runtime(core: &str) -> String {
    let mut s = core.to_string();
    for m in modules() {
        s = overlay::overlay(&s, m.text);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn certus_chunk_header_holds_data_end() {
        let mut s = include_str!("../../../lib/gc/gc.fi").to_string();
        for m in CERTUS {
            s = overlay::overlay(&s, m.text);
        }
        let items = overlay::items(&s);
        let chunk_new = items.iter().find(|i| i.name == "__gc_chunk_new").expect("missing __gc_chunk_new");
        let body = &s[chunk_new.start..chunk_new.end];
        assert!(body.contains("*((p + 32) as *mut u64) = p + CHUNK_HEADER + block * count"), "chunk word 32 must be the data end");
        assert!(s.contains("a < __gc_ld64(ci +% 32)"), "the parallel block lookup reads the data end");
    }

    // The stop-the-world handshake exists once, in gc.fi: an overlay copy would
    // silently keep the old protocol in the certus profile (r358).
    #[test]
    fn certus_overlay_does_not_fork_the_stop_protocol() {
        const PROTOCOL: [&str; 10] = [
            "__thread_state_report", "__thread_state_set", "__thread_blocked_out",
            "__thread_resume", "__thread_park", "__thread_safepoint", "__thread_lock_slow",
            "__gc_stw_an", "__gc_stw_out", "thread_init",
        ];
        for m in CERTUS {
            for item in overlay::items(m.text) {
                assert!(!PROTOCOL.contains(&item.name), "certus overlay redefines {}", item.name);
            }
        }
    }

    // One copy per item: an overlay that only repeats the core, even with
    // wrapping operators, drifts silently when the core gets a fix (r1819).
    #[test]
    fn certus_overlay_has_no_copies_of_core_items() {
        let core = include_str!("../../../lib/gc/gc.fi");
        let core_items = overlay::items(core);
        for m in CERTUS {
            for item in overlay::items(m.text) {
                let copy = core_items.iter().any(|c| c.name == item.name && plain(&core[c.start..c.end]) == plain(&m.text[item.start..item.end]));
                assert!(!copy, "certus overlay copies {} from gc.fi", item.name);
            }
        }
    }

    // Source text without comments, layout and the wrapping mark of + - *.
    fn plain(src: &str) -> String {
        let words: Vec<&str> = src.lines().map(|l| l.split("//").next().unwrap_or("")).flat_map(str::split_whitespace).collect();
        words.join(" ").replace("+%", "+").replace("-%", "-").replace("*%", "*")
    }

    #[test]
    fn certus_overlay_keeps_core_and_adds_api() {
        let core = include_str!("../../../lib/gc/gc.fi");
        let mut s = core.to_string();
        for m in CERTUS {
            s = overlay::overlay(&s, m.text);
        }
        for f in ["fn gc_perm_seal(", "fn gc_set_step_hook(", "fn __gc_block_of_slow(", "fn gc_init("] {
            assert!(s.contains(f), "missing {}", f);
        }
        assert!(s.contains(&format!("const S_CARDON: u64 = {}", CARDON_OFF)));
        let names: Vec<&str> = overlay::items(&s).iter().map(|i| i.name).collect();
        let mut seen = std::collections::HashSet::new();
        for n in &names {
            assert!(seen.insert(*n), "duplicate item {}", n);
        }
        let mut offs = std::collections::HashMap::new();
        for line in s.lines() {
            if let Some(rest) = line.strip_prefix("const S_") {
                if let Some((name, v)) = rest.split_once(": u64 = ") {
                    if let Ok(n) = v.trim().parse::<u64>() {
                        if (2048..4096).contains(&n) {
                            assert!(offs.insert(n, name.to_string()).is_none(), "state offset {} used twice ({})", n, name);
                        }
                    }
                }
            }
        }
    }
}
