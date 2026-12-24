// SPDX-License-Identifier: MPL-2.0
//! The stable code of every diagnostic (`error[F0123]: ..`).
//!
//! The registry is data (`lib/diagnostics/codes.tsv`), shared with the
//! self-hosted compiler (`lib/diagnostics/codes.fi`, same matching rule). A
//! message is found by its wording, so no call site has to name a code.

const REGISTRY: &str = include_str!("../../lib/diagnostics/codes.tsv");

/// Command line, file, tool and package failures that have no line of their own.
const DRIVER: &str = "F0001";

/// What a message without a registry line gets; `tools/diagcodes` rejects it.
pub const UNCODED: &str = "F0000";

const SLOT: &str = "{}";

/// The fixed octets of `pattern` if it matches `msg`, else `None`.
fn fit(pattern: &str, msg: &str) -> Option<usize> {
    let mut parts = pattern.split(SLOT);
    let head = parts.next().unwrap_or("");
    let mut rest = msg.strip_prefix(head)?;
    let mut fixed = head.len();
    let mut parts = parts.peekable();
    if parts.peek().is_none() {
        return rest.is_empty().then_some(fixed);
    }
    while let Some(part) = parts.next() {
        fixed += part.len();
        if parts.peek().is_none() {
            return rest.ends_with(part).then_some(fixed);
        }
        rest = &rest[rest.find(part)? + part.len()..];
    }
    None
}

/// The code of the most specific pattern that matches the first line of `msg`;
/// on a tie the earlier line of the registry wins.
pub fn code_of(msg: &str) -> &'static str {
    let msg = msg.split('\n').next().unwrap_or("");
    let mut best = (UNCODED, 0);
    for line in REGISTRY.lines() {
        let mut fields = line.split('\t');
        let (Some(code), Some(_title), Some(pattern)) = (fields.next(), fields.next(), fields.next()) else {
            continue;
        };
        if let Some(fixed) = fit(pattern, msg) {
            if fixed > best.1 {
                best = (code, fixed);
            }
        }
    }
    best.0
}

/// `error[F0123]: msg`
pub fn headline(severity: &str, msg: &str) -> String {
    format!("{}[{}]: {}", severity, code_of(msg), msg)
}

/// A driver report (`error: ..` lines, no source position) with codes added.
pub fn coded_report(report: &str) -> String {
    if crate::diag_json::on() {
        return json_report(report);
    }
    report
        .split_inclusive('\n')
        .map(|line| match line.strip_prefix("error: ") {
            Some(msg) => {
                format!("error[{}]: {}", driver_code(msg.trim_end()), msg)
            }
            None => line.to_string(),
        })
        .collect()
}

fn driver_code(msg: &str) -> &'static str {
    match code_of(msg) {
        UNCODED => DRIVER,
        code => code,
    }
}

/// One JSON line per `error: ` line; what follows belongs to it as a note.
fn json_report(report: &str) -> String {
    let mut found: Vec<(&str, String)> = Vec::new();
    for line in report.lines() {
        match line.strip_prefix("error: ") {
            Some(msg) => found.push((msg, String::new())),
            None => {
                if let Some((_, note)) = found.last_mut() {
                    note.push_str(line.trim_start_matches("note: "));
                    note.push('\n');
                }
            }
        }
    }
    found
        .iter()
        .map(|(msg, note)| crate::diag_json::plain("error", driver_code(msg), msg, note.trim_end()))
        .collect()
}

/// `eprintln!` for a driver failure, with its code.
macro_rules! driver_error {
    ($($arg:tt)*) => {
        eprint!("{}", $crate::codes::coded_report(&format!("error: {}\n", format_args!($($arg)*))))
    };
}
pub(crate) use driver_error;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_match_any_text() {
        assert_eq!(fit("unknown name '{}'", "unknown name 'y'"), Some(15));
        assert_eq!(fit("unknown name '{}'", "unknown field 'y'"), None);
        assert_eq!(fit("{} takes {} argument(s)", "'f' takes 2 argument(s)"), Some(19));
        assert_eq!(fit("plain text", "plain text and more"), None);
    }

    #[test]
    fn report_lines_get_codes() {
        assert_eq!(coded_report("error: no such wording\nnote: n\n"), "error[F0001]: no such wording\nnote: n\n");
    }
}
