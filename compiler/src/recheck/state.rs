// SPDX-License-Identifier: MPL-2.0
//! What the last full check leaves behind: the tokens of every declaration and
//! what its analyses found out about every function.
//!
//! It is written after a full check without errors and never changed by a
//! partial one, so mistakes cannot add up from edit to edit.

use super::codec::{Reader, Writer};
use super::names;
use super::session::{Facts, Found, Topic};
use super::split::{split, Item, Kind};
use super::tokens::{self, Words};
use super::warnings::{self, Stored};
use crate::buildcache::fast_sum;
use crate::callgraph::groups_of;
use crate::diag::{Diags, Span};
use crate::fx::{HashMap, HashSet};
use crate::lexer::Token;
use crate::modules::{LibraryDirs, SourceFile};
use std::ops::Range;
use std::path::PathBuf;

const MAGIC: &[u8; 8] = b"FIRNRE02";
pub(super) const HEAD: usize = MAGIC.len() + size_of::<u64>();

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

/// Added to the code of the kind.
const EVALUATED: u8 = 0x80;
const PINNED: u8 = 0x40;

/// Place of a declaration: file and number of the item in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct Place {
    pub file: u32,
    pub item: u32,
}

/// A declaration whose tokens are still bytes.
pub(super) struct StoredItem {
    pub kind: Kind,
    /// as in `Item`
    pub evaluated: bool,
    pub pinned: bool,
    name: u32,
    owner: u32,
    pub line: u32,
    pub col: u32,
    head: Range<usize>,
    /// line of the `{`; without a body the bytes are empty
    body_line: u32,
    body: Range<usize>,
}

pub(super) struct StoredFile {
    pub path: String,
    /// `digest_hex` of the text
    pub digest: String,
    /// what it makes the compiler load on its own (`demands.rs`)
    pub demands: Vec<String>,
    /// `a.b` of `import a.b` and the number of the file
    pub imports: Vec<(String, u32)>,
    pub items: Vec<StoredItem>,
}

pub(super) struct Function {
    name: u32,
    pub home: Option<Place>,
    pub arity: usize,
    /// place among the functions of the program
    pub order: u32,
    /// as in `FoundFunction`
    pub is_lazy: bool,
    /// sorted
    pub callees: Vec<u32>,
    /// as in `FoundFunction`, sorted
    pub uses: Vec<u32>,
    facts: Vec<(u8, Range<usize>)>,
}

pub(super) struct State {
    bytes: Vec<u8>,
    words: Vec<String>,
    pub files: Vec<StoredFile>,
    /// sorted by name
    pub functions: Vec<Function>,
    /// functions that call each other in a circle
    groups: Vec<Vec<u32>>,
    /// function -> its group
    group: HashMap<u32, usize>,
    pub warnings: Vec<Stored>,
    /// What the check read besides the sources, as `Extras::lines`.
    pub inputs: String,
}

impl StoredItem {
    /// Bytes of all its tokens.
    pub fn size(&self) -> usize {
        self.head.len() + self.body.len()
    }
}

impl State {
    pub fn item(&self, at: Place) -> &StoredItem {
        &self.files[at.file as usize].items[at.item as usize]
    }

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

    pub fn function_name_of(&self, function: &Function) -> &str {
        self.word(function.name)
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

    /// The functions that call each other in a circle with this one.
    pub fn group_of(&self, function: u32) -> &[u32] {
        self.group.get(&function).map_or(&[], |&g| &self.groups[g])
    }

    /// The numbers of these words.
    pub fn numbers_of(&self, names: &HashSet<String>) -> HashSet<u32> {
        let named = self.words.iter().enumerate().filter(|(_, w)| names.contains(*w));
        named.map(|(i, _)| i as u32).collect()
    }

    /// Does the declaration use one of `names` anywhere? `numbers` are those of the same names.
    pub fn mentions(&self, item: &StoredItem, names: &HashSet<String>, numbers: &HashSet<u32>) -> Option<bool> {
        let in_text = |text: &str| names.iter().any(|n| names::is_in_text(text, n));
        let any = |part: &Range<usize>| tokens::mention(self.bytes.get(part.clone())?, numbers, &in_text);
        Some(any(&item.head)? || any(&item.body)?)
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

    /// The declaration around a place, and the line it starts in.
    fn start_of(&self, span: Span) -> Option<(Place, u32)> {
        let home = self.of(span)?;
        Some((home, self.starts[home.file as usize][home.item as usize].0))
    }
}

/// The bytes of a state, or `None` for a program whose files cannot be cut.
pub(super) fn build(files: &[SourceFile], found: Found, inputs: &str) -> Option<Vec<u8>> {
    let cut: Vec<(Vec<Token>, Vec<Item>)> = files.iter().map(cut_file).collect::<Option<_>>()?;
    let homes = Homes::new(&cut);
    let numbers = file_numbers(files);
    if numbers.len() != files.len() {
        return None;
    }
    let libraries = LibraryDirs::find();
    let mut words = Words::default();
    let mut body = Writer::default();
    body.length(files.len());
    for (file, (toks, items)) in files.iter().zip(&cut) {
        write_file(file, libraries.holds(&file.path), &numbers, toks, items, &mut words, &mut body)?;
    }
    warnings::write(&found, |span| homes.start_of(span), &mut body)?;
    write_functions(found, &homes, &mut words, &mut body);
    body.text(inputs);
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

fn file_numbers(files: &[SourceFile]) -> HashMap<PathBuf, u32> {
    files.iter().map(|f| (crate::disk::canonical(&f.path), f.id)).collect()
}

fn write_file(
    file: &SourceFile,
    is_library: bool,
    numbers: &HashMap<PathBuf, u32>,
    toks: &[Token],
    items: &[Item],
    words: &mut Words,
    out: &mut Writer,
) -> Option<()> {
    out.text(&file.path.display().to_string());
    out.text(&crate::keyhash::digest_hex(file.src.as_bytes()));
    let demands = crate::demands::of(&file.src, toks, file.id == 0, is_library);
    out.length(demands.len());
    demands.iter().for_each(|d| out.text(d));
    out.length(file.imports.len());
    for (name, path) in &file.imports {
        out.text(name);
        out.number((*numbers.get(&crate::disk::canonical(path))?).into());
    }
    out.length(items.len());
    for item in items {
        let evaluated = if item.evaluated { EVALUATED } else { 0 };
        let pinned = if item.pinned { PINNED } else { 0 };
        out.byte(item.kind as u8 | evaluated | pinned);
        out.number(words.number_of(&item.name).into());
        out.number(words.number_of(&item.owner).into());
        out.number(toks[item.start].span.col.into());
        write_tokens(&toks[item.start..item.body], words, out);
        write_tokens(&toks[item.body..item.end], words, out);
    }
    Some(())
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
    let sorted = |functions: &[u32]| {
        let mut new: Vec<usize> = functions.iter().map(|&f| number[f as usize] as usize).collect();
        new.sort_unstable();
        new
    };
    let callees: Vec<Vec<usize>> = order.iter().map(|&i| sorted(&found.functions[i].callees)).collect();
    out.length(order.len());
    for (&place, callees) in order.iter().zip(&callees) {
        let f = &found.functions[place];
        out.number(words.number_of(&f.name).into());
        match homes.of(f.span) {
            Some(home) => {
                out.number(u64::from(home.file) + 1);
                out.number(home.item.into());
            }
            None => out.byte(0),
        }
        out.length(f.arity);
        out.length(place);
        out.byte(u8::from(f.is_lazy));
        write_numbers(callees, out);
        write_numbers(&sorted(&f.uses), out);
        let facts = facts.remove(&f.name).unwrap_or_default();
        out.length(facts.len());
        for (topic, fact) in facts {
            out.byte(topic as u8);
            out.raw(&fact);
        }
    }
    let circles: Vec<Vec<usize>> = groups_of(&callees).into_iter().filter(|g| g.len() > 1).collect();
    out.length(circles.len());
    circles.iter().for_each(|c| write_numbers(c, out));
}

fn write_numbers(numbers: &[usize], out: &mut Writer) {
    out.length(numbers.len());
    numbers.iter().for_each(|&n| out.length(n));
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

// ------------------------------------------------------------------ Reading

/// The checksum in the head of a state.
pub(super) fn sum_of(bytes: &[u8]) -> Option<u64> {
    Some(u64::from_le_bytes(*bytes.strip_prefix(MAGIC)?.first_chunk::<8>()?))
}

pub(super) fn load(bytes: Vec<u8>) -> Option<State> {
    if sum_of(&bytes)? != fast_sum(&bytes[HEAD..]) {
        return None;
    }
    let mut r = Reader::new(&bytes);
    r.skip(HEAD)?;
    let words = r.list(|r| Some(r.text()?.to_string()))?;
    let files = r.list(read_file)?;
    let warnings = r.list(warnings::read)?;
    let functions = r.list(read_function)?;
    let groups = r.list(|r| r.list(Reader::small))?;
    let group = groups.iter().enumerate().flat_map(|(i, g)| g.iter().map(move |&f| (f, i))).collect();
    let inputs = r.text()?.to_string();
    r.at_end().then_some(())?;
    Some(State { words, files, warnings, functions, groups, group, inputs, bytes })
}

fn read_file(r: &mut Reader) -> Option<StoredFile> {
    Some(StoredFile {
        path: r.text()?.to_string(),
        digest: r.text()?.to_string(),
        demands: r.list(|r| Some(r.text()?.to_string()))?,
        imports: r.list(|r| Some((r.text()?.to_string(), r.small()?)))?,
        items: r.list(read_item)?,
    })
}

fn read_item(r: &mut Reader) -> Option<StoredItem> {
    let code = r.byte()?;
    let kind = *KINDS.get(usize::from(code & !(EVALUATED | PINNED)))?;
    let (name, owner, col) = (r.small()?, r.small()?, r.small()?);
    let (line, head) = (r.small()?, r.range()?);
    let (body_line, body) = (r.small()?, r.range()?);
    let (evaluated, pinned) = (code & EVALUATED != 0, code & PINNED != 0);
    Some(StoredItem { kind, evaluated, pinned, name, owner, line, col, head, body_line, body })
}

fn read_function(r: &mut Reader) -> Option<Function> {
    let name = r.small()?;
    let home = match r.small()? {
        0 => None,
        file => Some(Place { file: file - 1, item: r.small()? }),
    };
    let arity = r.length()?;
    let (order, is_lazy) = (r.small()?, r.byte()? != 0);
    let (callees, uses) = (r.list(Reader::small)?, r.list(Reader::small)?);
    let facts = r.list(|r| Some((r.byte()?, r.range()?)))?;
    Some(Function { name, home, arity, order, is_lazy, callees, uses, facts })
}

#[cfg(test)]
mod tests {
    use super::super::session::{FoundFunction, TOPICS};
    use super::*;

    const TEXT: &str = "import std.io\nconst N: i32 = 3\nfn b() -> i32 { return N }\n\nfn a() {\n  b()\n}\n";

    fn state() -> Vec<u8> {
        let file = SourceFile {
            id: 0,
            path: "a.fi".into(),
            src: TEXT.to_string(),
            imports: vec![("self".to_string(), "a.fi".into())],
        };
        let function = |name: &str, line, callees| FoundFunction {
            name: name.to_string(),
            span: Span { file: 0, line, col: 1, len: 2 },
            arity: 0,
            open: true,
            is_lazy: false,
            callees,
            uses: Vec::new(),
        };
        let functions = vec![function("b", 3, vec![]), function("a", 5, vec![0])];
        let mut facts = Facts::default();
        facts.insert((Topic::Escape, "b".to_string()), vec![7, 8]);
        build(&[file], Found { functions, facts, ..Found::default() }, "in").unwrap()
    }

    #[test]
    fn a_state_comes_back() {
        let s = load(state()).unwrap();
        assert_eq!(s.files[0].imports[0], ("self".to_string(), 0));
        let (a, b) = (s.function("a").unwrap(), s.function("b").unwrap());
        assert_eq!(s.functions[a].callees, vec![b as u32]);
        assert_eq!(s.functions[a].home, Some(Place { file: 0, item: 3 }));
        assert_eq!(s.fact(b, Topic::Escape), Some(&[7, 8][..]));
        assert_eq!(s.fact(a, Topic::Escape), None);
        assert_eq!(s.function("c"), None);
        assert_eq!(s.inputs, "in");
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
