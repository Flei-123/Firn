// SPDX-License-Identifier: MPL-2.0
//! Diagnostics: collecting and printing error messages with file, line, column,
//! source line and marker.
//!
//! Output format (binding, the negative tests depend on it):
//!
//! ```text
//! error[F0123]: expected ')' after the argument list
//!   --> tests/neg/bad_call.fi:7:22
//!    |
//!  7 |     let x = add(1, 2 ;
//!    |                      ^ here
//! ```
//!
//! Round 64 adds a third line under the marker: `= help: …` — the
//! SUGGESTION. `note` explains why something is wrong, `help` says what to
//! write instead. Both texts are optional and are rendered in that order.
//! The counterpart in Firn is `lib/firnc1/diag.fi`; the two renderings have
//! to be identical octet for octet, and `tools/lex_compare.sh` checks
//! exactly that over the whole corpus.

use std::cell::OnceCell;
use std::path::PathBuf;

/// Source position. `line`/`col` are 1-based, `col` and `len` count
/// CHARACTERS (not bytes), so that the marker sits right under UTF-8.
/// `file` is the number of the source file in the source map of `Diags`
/// (0 = root file). Programs made of a single file always use 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub file: u32,
    pub line: u32,
    pub col: u32,
    pub len: u32,
}

impl Span {
    pub fn new(line: u32, col: u32, len: u32) -> Span {
        Span {
            file: 0,
            line,
            col,
            len: if len == 0 { 1 } else { len },
        }
    }
    /// Position in a particular source file (module system, `modules.rs`).
    pub fn in_file(file: u32, line: u32, col: u32, len: u32) -> Span {
        Span {
            file,
            line,
            col,
            len: if len == 0 { 1 } else { len },
        }
    }
    /// Placeholder position for diagnostics without a real location.
    pub fn none() -> Span {
        Span {
            file: 0,
            line: 0,
            col: 0,
            len: 1,
        }
    }
    pub fn is_none(&self) -> bool {
        self.line == 0
    }
}

#[derive(Clone, Debug)]
pub struct Diag {
    pub msg: String,
    pub span: Span,
    pub label: String,
    pub note: Option<String>,
    /// Round 64: the suggestion, rendered as `= help: …`.
    pub help: Option<String>,
}

/// One source file of the source map.
struct SourceFileEntry {
    name: String,
    text: Text,
    /// cut on the first look: most runs never show a line
    lines: OnceCell<Vec<String>>,
}

enum Text {
    Here(String),
    /// read when a message needs it (`recheck/`: the file did not change since the last check)
    OnDisk(PathBuf),
}

impl SourceFileEntry {
    fn new(name: &str, text: Text) -> SourceFileEntry {
        SourceFileEntry { name: name.to_string(), text, lines: OnceCell::new() }
    }

    fn lines(&self) -> &[String] {
        self.lines.get_or_init(|| match &self.text {
            Text::Here(text) => cut(text),
            Text::OnDisk(path) => cut(&std::fs::read_to_string(path).unwrap_or_default()),
        })
    }
}

fn cut(text: &str) -> Vec<String> {
    text.split('\n').map(|l| l.trim_end_matches('\r').to_string()).collect()
}

/// Collects diagnostics for one compilation. Since the module system a
/// compilation may span several files; `Span::file` picks the file.
pub struct Diags {
    files: Vec<SourceFileEntry>,
    items: Vec<Diag>,
    /// Upper bound, so that broken input cannot produce a flood of errors.
    max: usize,
    /// A type check only asked for types: whatever it says is thrown away.
    probe: bool,
}

const TABWIDTH: usize = 4;

fn expand_tabs(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c == '\t' {
            for _ in 0..TABWIDTH {
                out.push(' ');
            }
        } else {
            out.push(c);
        }
    }
    out
}

impl Diags {
    /// The collector of a throwaway type check.
    pub(crate) fn probe() -> Diags {
        let mut d = Diags::new("<probe>", "");
        d.probe = true;
        d
    }

    pub(crate) fn is_probe(&self) -> bool {
        self.probe
    }

    pub fn new(file: &str, src: &str) -> Diags {
        let mut d = Diags::nameless();
        d.add_file(file, src);
        d
    }

    /// Without a file yet; the root file has to be added first.
    pub(crate) fn nameless() -> Diags {
        Diags { files: Vec::new(), items: Vec::new(), max: 40, probe: false }
    }

    /// Takes one more source file into the map and yields its number.
    pub fn add_file(&mut self, file: &str, src: &str) -> u32 {
        self.push_file(SourceFileEntry::new(file, Text::Here(src.to_string())))
    }

    /// Like `add_file` for a file whose text is read only when a message shows a line of it.
    pub(crate) fn add_file_on_disk(&mut self, file: &str) -> u32 {
        self.push_file(SourceFileEntry::new(file, Text::OnDisk(PathBuf::from(file))))
    }

    fn push_file(&mut self, file: SourceFileEntry) -> u32 {
        self.files.push(file);
        self.files.len() as u32 - 1
    }

    /// Name of the source file carrying the number `file`.
    pub fn file_name(&self, file: u32) -> &str {
        self.files
            .get(file as usize)
            .map(|f| f.name.as_str())
            .unwrap_or("<unknown>")
    }

    /// Error with the standard marker ("here").
    pub fn error(&mut self, span: Span, msg: impl Into<String>) {
        self.push(Diag {
            msg: msg.into(),
            span,
            label: "here".to_string(),
            note: None,
            help: None,
        });
    }

    /// Error plus one extra explanation line ("note: ...").
    pub fn error_note(&mut self, span: Span, msg: impl Into<String>, note: impl Into<String>) {
        self.push(Diag {
            msg: msg.into(),
            span,
            label: "here".to_string(),
            note: Some(note.into()),
            help: None,
        });
    }

    /// Round 64: error plus a SUGGESTION ("help: ..."). `note` says why
    /// something is wrong, `help` says what to write instead.
    pub fn error_help(&mut self, span: Span, msg: impl Into<String>, help: impl Into<String>) {
        self.push(Diag {
            msg: msg.into(),
            span,
            label: "here".to_string(),
            note: None,
            help: Some(help.into()),
        });
    }

    /// Round 64: error with a suggestion, if there is one -- otherwise a
    /// plain error. Saves the `match` at every call site.
    pub fn error_maybe_help(&mut self, span: Span, msg: impl Into<String>, help: Option<String>) {
        match help {
            Some(h) => self.error_help(span, msg, h),
            None => self.error(span, msg),
        }
    }

    /// Takes up a diagnostic built elsewhere (e.g. from module resolution).
    pub fn report(&mut self, d: Diag) {
        self.push(d);
    }

    fn push(&mut self, d: Diag) {
        // Suppress duplicate messages at the same place (error recovery).
        if self
            .items
            .iter()
            .any(|o| o.span == d.span && o.msg == d.msg)
        {
            return;
        }
        if self.items.len() < self.max {
            self.items.push(d);
        }
    }

    /// Where the errors are.
    pub(crate) fn spans(&self) -> impl Iterator<Item = Span> + '_ {
        self.items.iter().map(|d| d.span)
    }

    pub fn has_errors(&self) -> bool {
        !self.items.is_empty()
    }
    /// Forgets every message behind the first `n` (of a check whose result is thrown away).
    pub(crate) fn keep_first(&mut self, n: usize) {
        self.items.drain(n..);
    }
    pub fn count(&self) -> usize {
        self.items.len()
    }
    pub fn is_full(&self) -> bool {
        self.items.len() >= self.max
    }
    pub fn file(&self) -> &str {
        self.file_name(0)
    }

    /// The source line (1-based) of a file of the map, without the line ending.
    pub fn source_line_in(&self, file: u32, line: u32) -> &str {
        if line == 0 {
            return "";
        }
        match self.files.get(file as usize) {
            Some(f) => f.lines().get((line - 1) as usize).map(|s| s.as_str()).unwrap_or(""),
            None => "",
        }
    }

    /// All collected diagnostics as text.
    pub fn render(&self) -> String {
        let mut out = String::new();
        for d in &self.items {
            out.push_str(&self.render_one(d));
        }
        if self.items.len() > 1 {
            out.push_str(&format!("{} errors found\n", self.items.len()));
        }
        out
    }

    fn render_one(&self, d: &Diag) -> String {
        let mut out = String::new();
        out.push_str(&crate::codes::headline("error", &d.msg));
        out.push('\n');
        let fname = self.file_name(d.span.file);
        if d.span.is_none() {
            out.push_str(&format!("  --> {}\n", fname));
            if let Some(n) = &d.note {
                out.push_str(&format!("  note: {}\n", n));
            }
            if let Some(h) = &d.help {
                out.push_str(&format!("  help: {}\n", h));
            }
            return out;
        }
        let nstr = d.span.line.to_string();
        let w = nstr.len();
        let pad = " ".repeat(w + 1);
        out.push_str(&format!(
            "{}--> {}:{}:{}\n",
            pad, fname, d.span.line, d.span.col
        ));
        out.push_str(&format!("{} |\n", pad));
        let raw = self.source_line_in(d.span.file, d.span.line);
        let shown = expand_tabs(raw);
        out.push_str(&format!("{:>w$} | {}\n", nstr, shown, w = w + 1));
        // Column offset that accounts for expanded tabs.
        let mut vis = 0usize;
        for (i, c) in raw.chars().enumerate() {
            if i + 1 >= d.span.col as usize {
                break;
            }
            vis += if c == '\t' { TABWIDTH } else { 1 };
        }
        let carets = "^".repeat(d.span.len.max(1) as usize);
        out.push_str(&format!(
            "{} | {}{} {}\n",
            pad,
            " ".repeat(vis),
            carets,
            d.label
        ));
        if let Some(n) = &d.note {
            out.push_str(&format!("{} = note: {}\n", pad, n));
        }
        if let Some(h) = &d.help {
            out.push_str(&format!("{} = help: {}\n", pad, h));
        }
        out
    }

    /// Round 64 -- the collected diagnostics as (position, text, suggestion)
    /// for the language server. `render()` produces the form for the console;
    /// an editor needs the parts.
    pub fn items_for_lsp(&self) -> Vec<(Span, String, Option<String>)> {
        self.items
            .iter()
            .map(|d| (d.span, d.msg.clone(), d.help.clone()))
            .collect()
    }

    /// The `--diag=json` line of one diagnostic of this source map.
    pub(crate) fn json_line(&self, severity: &str, d: &Diag) -> String {
        let file = self.files.get(d.span.file as usize);
        let lines = file.map(SourceFileEntry::lines).unwrap_or_default();
        crate::diag_json::diagnostic(severity, d, self.file_name(d.span.file), lines)
    }

    /// A warning never stops the build, so it is printed at once instead of collected.
    /// Every warning goes through here: one head with its stable code, one JSON form.
    pub fn warn(&self, span: Span, msg: String) {
        if crate::recheck::keep_warning(span, &msg) {
            return;
        }
        // Through the cache, so that a later hit prints it again.
        if crate::diag_json::on() {
            let warning = Diag { msg, span, label: "here".into(), note: None, help: None };
            crate::cacheextras::emit_warning(self.json_line("warning", &warning));
            return;
        }
        let head = crate::codes::headline("warning", &msg);
        let line = format!("{}:{}:{}: {}\n", self.file_name(span.file), span.line, span.col, head);
        crate::cacheextras::emit_warning(line);
    }

    /// Print to stderr.
    pub fn print(&self) {
        if crate::diag_json::on() {
            for d in &self.items {
                eprint!("{}", self.json_line("error", d));
            }
        } else if self.has_errors() {
            eprint!("{}", self.render());
        }
    }
}

// ------------------------------------------------------------- suggestions
//
// Round 64. A typo in a name is the most common mistake there is, and the
// compiler knows the right names -- it only has to say them. `nearest`
// picks out of a set of candidates the one that is closest to the wrong
// name, if it is close enough at all.
//
// THE YARDSTICK is the Levenshtein distance (insert, delete, replace, one
// step each). A candidate counts as a suggestion when the distance is at
// most a THIRD of the length of the wrong name, but at least 1 and at most
// 3. Without that upper bound `x` would suggest every other one-letter name
// and the message would become noise.
//
// The twin in Firn is `lib/firnc1/diag.fi::diag_nearest`; both have to
// choose the same name, otherwise the two compilers would say different
// things.
pub fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut line: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut before = line[0];
        line[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let replace = before + usize::from(ca != cb);
            before = line[j + 1];
            line[j + 1] = replace.min(line[j] + 1).min(line[j + 1] + 1);
        }
    }
    line[b.len()]
}

/// The largest distance that still counts as a typo for `name`.
pub fn tolerance(name: &str) -> usize {
    let n = name.chars().count();
    let t = n / 3;
    if t < 1 {
        1
    } else if t > 3 {
        3
    } else {
        t
    }
}

/// The candidate closest to `name`, or `None`. Ties go to the one that
/// comes first alphabetically, so that the answer does not depend on the
/// order of a hash table.
fn closest<'a>(name: &str, candidates: &[&'a str], skip_same: bool) -> Option<(usize, &'a str)> {
    let limit = tolerance(name);
    let mut best: Option<(usize, &'a str)> = None;
    for &c in candidates {
        if skip_same && c == name {
            continue;
        }
        let d = distance(name, c);
        if d > limit {
            continue;
        }
        let better = match best {
            None => true,
            Some((bd, bn)) => d < bd || (d == bd && c < bn),
        };
        if better {
            best = Some((d, c));
        }
    }
    best
}

const FOLD_MAX_LEN: usize = 64;

fn snake_form(name: &str) -> Option<String> {
    if name.len() > FOLD_MAX_LEN || !name.starts_with(|c: char| c.is_ascii_uppercase()) {
        return None;
    }
    let mut out = String::with_capacity(name.len() + 4);
    for (i, c) in name.chars().enumerate() {
        if c.is_ascii_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    Some(out)
}

/// The candidate closest to `name`, or `None`. A `PascalCase` name is also
/// tried in its `snake_case` form (the C# aliases of docs/PRELUDE.md), and
/// that form wins only when it is strictly closer. Ties go to the one that
/// comes first alphabetically, so that the answer does not depend on the
/// order of a hash table.
pub fn nearest<'a, I: IntoIterator<Item = &'a str>>(name: &str, candidates: I) -> Option<String> {
    let all: Vec<&str> = candidates.into_iter().collect();
    let direct = closest(name, &all, true);
    let folded = snake_form(name).and_then(|f| closest(&f, &all, false));
    match (direct, folded) {
        (Some((d, n)), Some((fd, fname))) => Some(if fd < d { fname } else { n }),
        (Some((_, n)), None) | (None, Some((_, n))) => Some(n),
        (None, None) => None,
    }
    .map(str::to_string)
}

/// `did you mean 'x'?` -- the wording of a suggestion, in ONE place, so that
/// both compilers cannot drift apart.
pub fn did_you_mean(name: &str) -> String {
    format!("did you mean '{}'?", name)
}
