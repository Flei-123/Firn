// SPDX-License-Identifier: MPL-2.0
//! Names in a piece of source text, and the declarations they can mean.

use super::split::Kind;
use super::state::Place;
use super::view::View;
use crate::fx::HashMap;
use crate::lexer::{TokKind, Token};
use std::cell::RefCell;
use std::rc::Rc;

/// Calls `found(module, name)` for every name in `toks`, those inside of interpolated texts
/// included. `module` is the word in front of the dot.
pub(super) fn each(toks: &[Token], found: &mut dyn FnMut(Option<&str>, &str)) {
    let word = |i: usize| match toks.get(i).map(|t| &t.kind) {
        Some(TokKind::Ident(w)) => Some(w.as_str()),
        _ => None,
    };
    for (i, t) in toks.iter().enumerate() {
        match &t.kind {
            TokKind::Ident(name) => {
                let is_member = i > 0 && toks[i - 1].kind == TokKind::Dot;
                found(i.checked_sub(2).filter(|_| is_member).and_then(word), name);
            }
            TokKind::FStr(text) => each_in_text(text, found),
            _ => {}
        }
    }
}

fn each_in_text(text: &str, found: &mut dyn FnMut(Option<&str>, &str)) {
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    for path in text.split(|c| !is_word(c) && c != '.') {
        let mut before = None;
        for name in path.split('.').filter(|n| !n.is_empty()) {
            found(before, name);
            before = Some(name);
        }
    }
}

/// Is `name` one of the words of an interpolated text?
pub(super) fn is_in_text(text: &str, name: &str) -> bool {
    let mut found = false;
    each_in_text(text, &mut |_, n| found |= n == name);
    found
}

type Declared = Rc<HashMap<String, Vec<Place>>>;

/// Finds the declarations that a partial check can leave out, by file and name.
pub(super) struct Files {
    /// per file: import alias -> file
    imports: Vec<HashMap<String, u32>>,
    /// per file: filled on the first look
    declared: RefCell<HashMap<u32, Declared>>,
}

impl Files {
    pub fn new(view: &View) -> Option<Files> {
        let imports = (0..view.file_count()).map(|file| imports_of(view, file)).collect::<Option<_>>()?;
        Some(Files { imports, declared: RefCell::default() })
    }

    /// What `module.name` or `name` in file number `file` can mean.
    pub fn find(&self, view: &View, file: u32, module: Option<&str>, name: &str) -> Vec<Place> {
        let file = match module {
            Some(module) => match self.imports[file as usize].get(module) {
                Some(&target) => target,
                None => return Vec::new(),
            },
            None => file,
        };
        self.declared_in(view, file).get(name).cloned().unwrap_or_default()
    }

    fn declared_in(&self, view: &View, file: u32) -> Declared {
        if let Some(known) = self.declared.borrow().get(&file) {
            return known.clone();
        }
        let mut names: HashMap<String, Vec<Place>> = HashMap::default();
        for at in view.places(file).filter(|&at| matches!(view.kind(at), Kind::Function | Kind::Const)) {
            names.entry(view.name(at).to_string()).or_default().push(at);
        }
        let names = Rc::new(names);
        self.declared.borrow_mut().insert(file, names.clone());
        names
    }
}

fn imports_of(view: &View, file: u32) -> Option<HashMap<String, u32>> {
    let targets = &view.state.files[file as usize].imports;
    let mut out = HashMap::default();
    for at in view.places(file).filter(|&at| view.kind(at) == Kind::Import) {
        let mut toks = Vec::new();
        view.head(at, &mut toks)?;
        let words: Vec<&str> = toks.iter().filter_map(|t| if let TokKind::Ident(w) = &t.kind { Some(w.as_str()) } else { None }).collect();
        let renamed = toks.iter().any(|t| t.kind == TokKind::KwAs);
        let path = &words[..words.len() - usize::from(renamed)];
        let path = path.join(".");
        let target = targets.iter().find(|(name, _)| *name == path);
        if let (Some(alias), Some((_, target))) = (words.last(), target) {
            out.insert(alias.to_string(), *target);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_with_their_module() {
        let text = "fn a() { io.print(x) y.z.w() f\"{b} {m.c}\" }";
        let toks = crate::lexer::lex_fragment(text, 0, &mut crate::diag::Diags::new("", text));
        let mut seen = Vec::new();
        each(&toks, &mut |m, n| seen.push(m.map_or(n.to_string(), |m| format!("{m}.{n}"))));
        assert_eq!(seen, ["a", "io", "io.print", "x", "y", "y.z", "z.w", "b", "m", "m.c"]);
        assert!(is_in_text("{m.c}", "c") && !is_in_text("{m.cc}", "c"));
    }
}
