// SPDX-License-Identifier: MPL-2.0
//! Internal module identity (r1395b).
//!
//! A module used to be known by its file stem alone, so `libc/io.fi` and
//! `std/io.fi` were both module `io`: their items mangled to the same
//! `io__write` and an `import libc.io` could bind to the wrong file. Here
//! every loaded file gets a unique internal name and every import is
//! resolved to the file it really loaded.

use crate::modules::SourceFile;
use crate::fx::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Alias that compiler-generated code (f-strings, print wrappers) uses for
/// `std.io`. A user cannot clash with it by naming a module `io`.
pub(crate) const STD_IO_ALIAS: &str = "__std_io";
const STD_IO_STEM: &str = "io";

/// `<STD_IO_ALIAS>.<member>`: the call name generated code writes.
pub(crate) fn std_io_call(member: &str) -> String {
    format!("{}.{}", STD_IO_ALIAS, member)
}

/// Position of every internal name, so that a lookup does not walk all modules
/// (quadratic with thousands of files). The first one wins, as a search would.
pub(crate) fn positions(names: &[String]) -> HashMap<&str, usize> {
    let mut at = HashMap::default();
    for (i, name) in names.iter().enumerate() {
        at.entry(name.as_str()).or_insert(i);
    }
    at
}

/// Unique internal name per file, index-aligned with `files`.
///
/// Library files claim their file stem first (the compiler hard-codes names
/// like `io__fmt_value`); any other file whose stem is taken becomes
/// `<directory>_<stem>`, numbered if that is taken too. Without a collision
/// every name stays the plain stem, so existing symbols do not change.
pub(crate) fn unique_names(files: &[SourceFile], stems: &[String], library: &[bool]) -> Vec<String> {
    let mut names = vec![String::new(); files.len()];
    let mut taken: HashSet<String> = HashSet::default();
    let order = (0..files.len()).filter(|i| library[*i]).chain((0..files.len()).filter(|i| !library[*i]));
    for i in order {
        if stems[i].is_empty() {
            continue; // root file and GC runtime live in the root namespace
        }
        let mut name = stems[i].clone();
        if taken.contains(&name) {
            name = free_name(&files[i].path, &stems[i], &taken);
        }
        taken.insert(name.clone());
        names[i] = name;
    }
    names
}

fn free_name(path: &Path, stem: &str, taken: &HashSet<String>) -> String {
    let dir = std::fs::canonicalize(path)
        .ok()
        .and_then(|p| p.parent().and_then(|d| d.file_name()).map(|n| n.to_string_lossy().to_string()))
        .unwrap_or_default();
    let dir: String = dir.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect();
    let base = if dir.is_empty() { format!("m_{}", stem) } else { format!("{}_{}", dir, stem) };
    let mut name = base.clone();
    let mut n = 2;
    while taken.contains(&name) {
        name = format!("{}_{}", base, n);
        n += 1;
    }
    name
}

/// For every file: import alias -> internal name of the file that import
/// loaded. An import the search did not record falls back to the stem.
pub(crate) fn import_names(
    files: &[SourceFile],
    names: &[String],
    imports: &[Vec<(String, String)>],
) -> Vec<HashMap<String, String>> {
    let by_key: HashMap<PathBuf, usize> = files.iter().enumerate().map(|(i, f)| (crate::disk::canonical(&f.path), i)).collect();
    files
        .iter()
        .zip(imports)
        .map(|(f, list)| {
            let mut map = HashMap::default();
            for (alias, path) in list {
                let target = f
                    .imports
                    .iter()
                    .find(|(p, _)| p == path)
                    .and_then(|(_, file)| by_key.get(&crate::disk::canonical(file)))
                    .map(|i| names[*i].clone())
                    .unwrap_or_else(|| path.rsplit('.').next().unwrap_or_default().to_string());
                map.insert(alias.clone(), target);
            }
            map
        })
        .collect()
}

/// Internal name of the std module that generated code reaches through
/// `STD_IO_ALIAS`, if the program loaded it (the file `std/io.fi` of a library).
pub(crate) fn std_io_name(files: &[SourceFile], names: &[String], stems: &[String], library: &[bool]) -> Option<String> {
    let in_std_dir = |f: &SourceFile| f.path.parent().and_then(|d| d.file_name()).is_some_and(|n| n == "std");
    (0..names.len())
        .find(|i| library[*i] && stems[*i] == STD_IO_STEM && in_std_dir(&files[*i]))
        .map(|i| names[i].clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(id: u32, path: &str) -> SourceFile {
        SourceFile { id, path: PathBuf::from(path), src: String::new(), imports: Vec::new() }
    }

    #[test]
    fn colliding_user_module_is_renamed_and_library_keeps_stem() {
        let files = vec![file(0, "main.fi"), file(1, "/nonexistent/libc/io.fi"), file(2, "/nonexistent/lib/std/io.fi")];
        let stems = vec![String::new(), "io".to_string(), "io".to_string()];
        let library = vec![false, false, true];
        let names = unique_names(&files, &stems, &library);
        assert_eq!(names[2], "io");
        assert_eq!(names[1], "m_io");
        assert_eq!(names[0], "");
    }

    #[test]
    fn non_colliding_names_stay_plain() {
        let files = vec![file(0, "main.fi"), file(1, "/x/a.fi")];
        let stems = vec![String::new(), "a".to_string()];
        assert_eq!(unique_names(&files, &stems, &[false, false])[1], "a");
    }
}
