// SPDX-License-Identifier: MPL-2.0
//! What the last full check leaves behind: the tokens of every declaration and
//! what its analyses found out about every function.
//!
//! It is written after a full check without errors and never changed by a
//! partial one, so mistakes cannot add up from edit to edit.

use super::codec::{Reader, Writer};
use super::session::{Facts, Found, Topic, TOPICS};
use super::split::{split, Item, Kind};
use super::tokens::{self, Words};
use crate::buildcache::fast_sum;
use crate::diag::{Diags, Span};
use crate::fx::HashMap;
use crate::lexer::Token;
use crate::modules::SourceFile;
use std::ops::Range;

const MAGIC: &[u8; 8] = b"FIRNRE01";
const HEAD: usize = MAGIC.len() + size_of::<u64>();

pub(super) const KINDS: [Kind; 12] = [
    Kind::Import,
    Kind::Export,
    Kind::Profile,
    Kind::Comptime,
    Kind::Function,
    Kind::GenericFunction,
    Kind::Type,
    Kind::Const,
    Kind::Static,
    Kind::Alias,
    Kind::ImplPart,
    Kind::Method,
];

/// Place of a declaration: file and number of the item in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct Place {
    pub file: u32,
    pub item: u32,
}

/// A declaration whose tokens are still bytes.
pub(super) struct StoredItem {
    pub kind: Kind,
    name: u32,
    owner: u32,
    pub line: u32,
    head: Range<usize>,
    /// line of the `{`; without a body the bytes are empty
    body_line: u32,
    body: Range<usize>,
}

pub(super) struct StoredFile {
    pub path: String,
    /// `digest_hex` of the text
    pub digest: String,
    /// as in `SourceFile::imports`
    pub imports: Vec<(String, String)>,
    pub items: Vec<StoredItem>,
}

pub(super) struct Function {
    name: u32,
    pub home: Option<Place>,
    pub arity: usize,
    pub callees: Vec<u32>,
    facts: Vec<(u8, Range<usize>)>,
}

/// A warning of the last full check.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct StoredWarning {
    pub function: String,
    pub span: Span,
    pub text: String,
}

pub(super) struct State {
    bytes: Vec<u8>,
    words: Vec<String>,
    pub files: Vec<StoredFile>,
    /// sorted by name
    pub functions: Vec<Function>,
    pub warnings: Vec<StoredWarning>,
}

impl State {
    pub fn word(&self, number: u32) -> &str {
        self.words.get(number as usize).map_or("", String::as_str)
    }

    pub fn name(&self, item: &StoredItem) -> &str {
        self.word(item.name)
    }

    pub fn owner(&self, item: &StoredItem) -> &str {
        self.word(item.owner)
    }

    pub fn function(&self, name: &str) -> Option<usize> {
        self.functions.binary_search_by(|f| self.word(f.name).cmp(name)).ok()
    }

    pub fn function_name(&self, function: usize) -> &str {
        self.word(self.functions[function].name)
    }

    pub fn function_names(&self) -> Vec<String> {
        self.functions.iter().map(|f| self.word(f.name).to_string()).collect()
    }

    pub fn fact(&self, function: usize, topic: Topic) -> Option<&[u8]> {
        let facts = &self.functions.get(function)?.facts;
        let at = facts.iter().find(|(t, _)| *t == topic as u8)?.1.clone();
        self.bytes.get(at)
    }

    /// Appends the tokens of a declaration up to its body, as part of file number `file`.
    pub fn head(&self, item: &StoredItem, file: u32, out: &mut Vec<Token>) -> Option<()> {
        tokens::read(self.bytes.get(item.head.clone())?, file, item.line, &self.words, out)
    }

    pub fn body(&self, item: &StoredItem, file: u32, out: &mut Vec<Token>) -> Option<()> {
        tokens::read(self.bytes.get(item.body.clone())?, file, item.body_line, &self.words, out)
    }

    pub fn has_body(&self, item: &StoredItem) -> bool {
        !item.body.is_empty()
    }
}

// ------------------------------------------------------------------ Writing

/// Number of a declaration by position in its file, for the functions of the checked program.
struct Homes {
    /// per file: first token of each item, in source order
    starts: Vec<Vec<(u32, u32)>>,
}

impl Homes {
    fn new(cut: &[(Vec<Token>, Vec<Item>)]) -> Homes {
        let start = |toks: &[Token], i: &Item| (toks[i.start].span.line, toks[i.start].span.col);
        Homes { starts: cut.iter().map(|(toks, items)| items.iter().map(|i| start(toks, i)).collect()).collect() }
    }

    fn of(&self, span: Span) -> Option<Place> {
        let starts = self.starts.get(span.file as usize)?;
        let behind = starts.partition_point(|&s| s <= (span.line, span.col));
        Some(Place { file: span.file, item: behind.checked_sub(1)? as u32 })
    }
}

/// The bytes of a state, or `None` for a program whose files cannot be cut.
pub(super) fn build(files: &[SourceFile], found: Found, warnings: &[StoredWarning]) -> Option<Vec<u8>> {
    let cut: Vec<(Vec<Token>, Vec<Item>)> = files.iter().map(cut_file).collect::<Option<_>>()?;
    let homes = Homes::new(&cut);
    let mut words = Words::default();
    let mut body = Writer::default();
    body.length(files.len());
    for (file, (toks, items)) in files.iter().zip(&cut) {
        write_file(file, toks, items, &mut words, &mut body);
    }
    write_functions(found, &homes, &mut words, &mut body);
    body.length(warnings.len());
    for w in warnings {
        body.text(&w.function);
        write_span(w.span, &mut body);
        body.text(&w.text);
    }
    let mut out = Writer::default();
    out.length(words.list.len());
    words.list.iter().for_each(|w| out.text(w));
    out.bytes.append(&mut body.bytes);
    let mut bytes = Vec::with_capacity(HEAD + out.bytes.len());
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&fast_sum(&out.bytes).to_le_bytes());
    bytes.append(&mut out.bytes);
    Some(bytes)
}

fn cut_file(file: &SourceFile) -> Option<(Vec<Token>, Vec<Item>)> {
    let mut dg = Diags::new("", "");
    let toks = crate::token_cache::lex_file_cached(&file.src, file.id, &mut dg);
    let one_file = toks.iter().all(|t| t.span.file == file.id);
    let items = split(&toks).filter(|_| one_file && !dg.has_errors())?;
    Some((toks.to_vec(), items))
}

fn write_file(file: &SourceFile, toks: &[Token], items: &[Item], words: &mut Words, out: &mut Writer) {
    out.text(&file.path.display().to_string());
    out.text(&crate::keyhash::digest_hex(file.src.as_bytes()));
    out.length(file.imports.len());
    for (name, path) in &file.imports {
        out.text(name);
        out.text(&path.display().to_string());
    }
    out.length(items.len());
    for item in items {
        out.byte(item.kind as u8);
        out.number(words.number_of(&item.name).into());
        out.number(words.number_of(&item.owner).into());
        write_tokens(&toks[item.start..item.body], words, out);
        write_tokens(&toks[item.body..item.end], words, out);
    }
}

fn write_tokens(toks: &[Token], words: &mut Words, out: &mut Writer) {
    let line = toks.first().map_or(0, |t| t.span.line);
    let mut bytes = Writer::default();
    tokens::write(toks, line, words, &mut bytes);
    out.number(line.into());
    out.raw(&bytes.bytes);
}

fn write_functions(found: Found, homes: &Homes, words: &mut Words, out: &mut Writer) {
    let mut facts = facts_by_function(found.facts);
    let mut order: Vec<usize> = (0..found.functions.len()).collect();
    order.sort_by(|&a, &b| found.functions[a].name.cmp(&found.functions[b].name));
    let mut number = vec![0u32; order.len()];
    order.iter().enumerate().for_each(|(new, &old)| number[old] = new as u32);
    out.length(order.len());
    for f in order.iter().map(|&i| &found.functions[i]) {
        out.number(words.number_of(&f.name).into());
        match homes.of(f.span) {
            Some(home) => {
                out.number(u64::from(home.file) + 1);
                out.number(home.item.into());
            }
            None => out.byte(0),
        }
        out.length(f.arity);
        out.length(f.callees.len());
        f.callees.iter().for_each(|&c| out.number(number[c as usize].into()));
        let facts = facts.remove(&f.name).unwrap_or_default();
        out.length(facts.len());
        for (topic, fact) in facts {
            out.byte(topic as u8);
            out.raw(&fact);
        }
    }
}

fn facts_by_function(facts: Facts) -> HashMap<String, Vec<(Topic, Vec<u8>)>> {
    let mut out: HashMap<String, Vec<(Topic, Vec<u8>)>> = HashMap::default();
    for ((topic, function), fact) in facts {
        out.entry(function).or_default().push((topic, fact));
    }
    // The bytes of two runs over one program are equal.
    out.values_mut().for_each(|f| f.sort_by_key(|(topic, _)| *topic as u8));
    out
}

fn write_span(span: Span, out: &mut Writer) {
    [span.file, span.line, span.col, span.len].iter().for_each(|&n| out.number(n.into()));
}

// ------------------------------------------------------------------ Reading

pub(super) fn load(bytes: Vec<u8>) -> Option<State> {
    let sum = bytes.strip_prefix(MAGIC)?.first_chunk::<8>()?;
    if u64::from_le_bytes(*sum) != fast_sum(&bytes[HEAD..]) {
        return None;
    }
    let mut r = Reader::new(&bytes);
    r.skip(HEAD)?;
    let words = r.list(|r| Some(r.text()?.to_string()))?;
    let files = r.list(read_file)?;
    let functions = r.list(read_function)?;
    let warnings = r.list(read_warning)?;
    r.at_end().then_some(())?;
    Some(State { words, files, functions, warnings, bytes })
}

fn read_file(r: &mut Reader) -> Option<StoredFile> {
    Some(StoredFile {
        path: r.text()?.to_string(),
        digest: r.text()?.to_string(),
        imports: r.list(|r| Some((r.text()?.to_string(), r.text()?.to_string())))?,
        items: r.list(read_item)?,
    })
}

fn read_item(r: &mut Reader) -> Option<StoredItem> {
    let kind = *KINDS.get(usize::from(r.byte()?))?;
    let (name, owner) = (r.small()?, r.small()?);
    let (line, head) = (r.small()?, r.range()?);
    let (body_line, body) = (r.small()?, r.range()?);
    Some(StoredItem { kind, name, owner, line, head, body_line, body })
}

fn read_function(r: &mut Reader) -> Option<Function> {
    let name = r.small()?;
    let home = match r.small()? {
        0 => None,
        file => Some(Place { file: file - 1, item: r.small()? }),
    };
    let arity = r.length()?;
    let callees = r.list(Reader::small)?;
    let facts = r.list(|r| Some((r.byte()?, r.range()?)))?;
    Some(Function { name, home, arity, callees, facts })
}

fn read_warning(r: &mut Reader) -> Option<StoredWarning> {
    let function = r.text()?.to_string();
    let span = Span { file: r.small()?, line: r.small()?, col: r.small()?, len: r.small()? };
    Some(StoredWarning { function, span, text: r.text()?.to_string() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recheck::session::FoundFunction;

    const TEXT: &str = "import std.io\nconst N: i32 = 3\nfn b() -> i32 { return N }\n\nfn a() {\n  b()\n}\n";

    fn state() -> Vec<u8> {
        let file = SourceFile {
            id: 0,
            path: "a.fi".into(),
            src: TEXT.to_string(),
            imports: vec![("std.io".to_string(), "lib/std/io.fi".into())],
        };
        let function = |name: &str, line, callees| FoundFunction {
            name: name.to_string(),
            span: Span { file: 0, line, col: 1, len: 2 },
            arity: 0,
            open: true,
            callees,
        };
        let functions = vec![function("b", 3, vec![]), function("a", 5, vec![0])];
        let mut facts = Facts::default();
        facts.insert((Topic::Escape, "b".to_string()), vec![7, 8]);
        let warning = StoredWarning { function: "a".to_string(), span: functions[1].span, text: "w".to_string() };
        build(&[file], Found { functions, facts }, &[warning]).unwrap()
    }

    #[test]
    fn a_state_comes_back() {
        let s = load(state()).unwrap();
        assert_eq!(s.files[0].imports[0].1, "lib/std/io.fi");
        let (a, b) = (s.function("a").unwrap(), s.function("b").unwrap());
        assert_eq!(s.functions[a].callees, vec![b as u32]);
        assert_eq!(s.functions[a].home, Some(Place { file: 0, item: 3 }));
        assert_eq!(s.fact(b, Topic::Escape), Some(&[7, 8][..]));
        assert_eq!(s.fact(a, Topic::Escape), None);
        assert_eq!(s.function("c"), None);
        assert_eq!(s.warnings[0].text, "w");
        let mut toks = Vec::new();
        let item = &s.files[0].items[3];
        s.head(item, 0, &mut toks).unwrap();
        s.body(item, 0, &mut toks).unwrap();
        let whole = crate::lexer::lex_file(TEXT, 0, &mut Diags::new("", TEXT));
        let last = &whole[whole.len() - 1 - toks.len()..whole.len() - 1];
        assert!(toks.iter().zip(last).all(|(a, b)| a.kind == b.kind && a.span == b.span));
    }

    #[test]
    fn every_damaged_byte_is_noticed() {
        let good = state();
        for i in 0..good.len() {
            let mut bad = good.clone();
            bad[i] ^= 0x10;
            assert!(load(bad).is_none(), "byte {i}");
            assert!(load(good[..i].to_vec()).is_none());
        }
    }

    #[test]
    fn kinds_keep_their_number() {
        assert!(KINDS.iter().enumerate().all(|(i, k)| *k as usize == i));
        assert!(TOPICS.iter().enumerate().all(|(i, t)| *t as usize == i));
    }
}
