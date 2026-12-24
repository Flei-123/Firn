// SPDX-License-Identifier: MPL-2.0
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::lsp::{parse_json, Json};

pub struct Finding {
    pub line: u32,
    pub col: u32,
    pub len: u32,
    pub message: String,
    pub severity: i64,
    pub code: String,
    /// The `edits` of the compiler's JSON line, for the quick fixes.
    pub edits: Vec<Json>,
}

const SEVERITY_ERROR: i64 = 1;
const SEVERITY_WARNING: i64 = 2;

pub fn check_buffer(real_path: &str, src: &str) -> Option<Vec<Finding>> {
    let exe = std::env::current_exe().ok()?;
    let temp = temp_beside(real_path)?;
    std::fs::write(&temp, src).ok()?;
    let output = Command::new(exe)
        .arg("--emit=fir-raw")
        .arg("--diag=json")
        .arg(&temp)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output();
    let _ = std::fs::remove_file(&temp);
    let output = output.ok()?;
    let text = String::from_utf8_lossy(&output.stderr).to_string();
    let temp_name = temp.file_name()?.to_string_lossy().to_string();
    Some(parse_report(&text, &temp_name))
}

fn temp_beside(real_path: &str) -> Option<PathBuf> {
    let dir = Path::new(real_path).parent()?;
    if !dir.is_dir() {
        return None;
    }
    Some(dir.join(format!(".firn-lsp-{}.fi", std::process::id())))
}

fn parse_report(report: &str, temp_name: &str) -> Vec<Finding> {
    report.lines().filter_map(|line| finding(&parse_json(line)?, temp_name)).collect()
}

fn field(object: &Json, key: &str) -> Option<String> {
    object.get(key).map(|v| v.text().to_string())
}

fn number(object: &Json, key: &str) -> u32 {
    object.get(key).map(|v| v.number().max(0) as u32).unwrap_or(0)
}

/// A diagnostic of another file is shown at the top of this one, with its place.
fn finding(object: &Json, temp_name: &str) -> Option<Finding> {
    let mut message = field(object, "message")?;
    for key in ["note", "help"] {
        if let Some(extra) = field(object, key) {
            message.push('\n');
            message.push_str(key);
            message.push_str(": ");
            message.push_str(&extra);
        }
    }
    let span = match object.get("spans") {
        Some(Json::Arr(spans)) => spans.first(),
        _ => None,
    };
    let file = field(object, "file").unwrap_or_default();
    let here = file.ends_with(temp_name) || file.is_empty();
    let (mut line, mut col, mut len) = (1, 1, 1);
    if let Some(s) = span {
        if here {
            (line, col, len) = (number(s, "line"), number(s, "col"), number(s, "len"));
        } else {
            message = format!("in {}:{}:{}: {}", file, number(s, "line"), number(s, "col"), message);
        }
    }
    let severity = match field(object, "severity").as_deref() {
        Some("warning") => SEVERITY_WARNING,
        _ => SEVERITY_ERROR,
    };
    let edits = match object.get("edits") {
        Some(Json::Arr(list)) if here => list.clone(),
        _ => Vec::new(),
    };
    let code = field(object, "code").unwrap_or_default();
    Some(Finding { line, col, len, message, severity, code, edits })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINE: &str = r#"{"code":"F0345","severity":"error","message":"unknown function 'foo'","file":"/w/.firn-lsp-1.fi","spans":[{"file":"/w/.firn-lsp-1.fi","line":3,"col":3,"len":3}],"help":"did you mean 'bar'?","edits":[{"line":3,"col":3,"len":3,"text":"bar","safe":true}]}"#;

    #[test]
    fn a_json_line_becomes_a_finding() {
        let found = parse_report(&format!("{LINE}\nnot json\n"), ".firn-lsp-1.fi");
        assert_eq!(found.len(), 1);
        let f = &found[0];
        assert_eq!((f.line, f.col, f.len, f.code.as_str()), (3, 3, 3, "F0345"));
        assert_eq!(f.message, "unknown function 'foo'\nhelp: did you mean 'bar'?");
        assert_eq!(f.edits.len(), 1);
    }

    #[test]
    fn a_finding_of_another_file_names_it() {
        let found = parse_report(LINE, "other.fi");
        assert_eq!((found[0].line, found[0].edits.len()), (1, 0));
        assert!(found[0].message.starts_with("in /w/.firn-lsp-1.fi:3:3: "));
    }
}
