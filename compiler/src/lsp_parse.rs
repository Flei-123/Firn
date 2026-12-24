// SPDX-License-Identifier: MPL-2.0
//! Parsing ONE file the way the compiler parses it, for the language server.

use std::path::Path;

use crate::ast::Program;
use crate::diag::Diags;
use crate::lexer;
use crate::package_world::World;

/// The parser reads `Name[..]` as a type only for names it was told about, so
/// every file of the compilation (prelude and imports included) is scanned first.
pub fn parse_file(path: &str, src: &str, dg: &mut Diags) -> Program {
    crate::parser::reset_hooks();
    // the files number from 1: 0 is the open document
    for (id, (stem, loaded)) in (1..).zip(loaded_sources(path)) {
        let mut ignored = Diags::new(path, &loaded);
        let toks = lexer::lex(&loaded, &mut ignored);
        crate::sema_generic::hook_prescan(&toks);
        crate::arraylen::prescan(id, &stem, &std::rc::Rc::new(toks));
    }
    let toks = lexer::lex(src, dg);
    crate::sema_generic::hook_prescan(&toks);
    crate::arraylen::prescan(0, "", &std::rc::Rc::new(toks.to_vec()));
    crate::parser::parse_module(&toks, dg, 0, 0)
}

/// The files as saved on disk. A file that cannot be resolved yet (never saved,
/// broken import) is parsed with its own declarations only.
fn loaded_sources(path: &str) -> Vec<(String, String)> {
    let world = World::ab_file(path).unwrap_or_else(|_| World::empty());
    crate::modules::resolve(Path::new(path), &world)
        .map(|files| files.into_iter().map(|f| (crate::modules::module_name(&f), f.src)).collect())
        .unwrap_or_default()
}
