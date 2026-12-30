// SPDX-License-Identifier: MPL-2.0
//! Property tests (docs/PROPERTY-TESTS.md): a `#[test]` with parameters, and
//! with `--test-contracts` every function with `requires` / `ensures`, runs on
//! generated inputs. This side writes Firn source text for the test binary;
//! generating, shrinking and reporting happen in `lib/std/prop/`.

mod contracts;
mod generators;
mod harness;
mod library;
mod plan;
mod settings;

pub(crate) use plan::{plan, Request};
pub(crate) use settings::Settings;

use std::cell::Cell;

use crate::modules::{LibraryDirs, SourceFile};

thread_local! {
    static WANTED: Cell<(bool, bool)> = const { Cell::new((false, false)) };
}

/// Called once the command line is read; module loading asks below.
pub(crate) fn request(test_mode: bool, contracts: bool) {
    WANTED.with(|w| w.set((test_mode, contracts)));
}

/// The runtime modules a test build needs without an `import` of its own.
pub(crate) fn runtime_imports(files: &[SourceFile]) -> Vec<Vec<String>> {
    let (test_mode, contracts) = WANTED.with(Cell::get);
    if !contracts && !(test_mode && any_property_test(files)) {
        return Vec::new();
    }
    ["engine", "values"].iter().map(|m| vec!["std".to_string(), "prop".to_string(), m.to_string()]).collect()
}

fn any_property_test(files: &[SourceFile]) -> bool {
    let libraries = LibraryDirs::find();
    files.iter().filter(|f| !libraries.holds(&f.path)).any(|f| has_property_test(&f.src))
}

/// A text scan is enough: a false hit only loads an unused library.
fn has_property_test(src: &str) -> bool {
    src.split("#[test]").skip(1).any(|after| {
        let Some(start) = after.find("fn ") else { return false };
        let Some(open) = after[start..].find('(') else { return false };
        !after[start + open + 1..].trim_start().starts_with(')')
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_tests_with_parameters_need_the_runtime() {
        assert!(has_property_test("#[test]\nfn a(x: i32) {}"));
        assert!(has_property_test("#[test]\n#[inline]\nfn a(\n    x: i32) {}"));
        assert!(!has_property_test("#[test]\nfn a() {}\nfn b(x: i32) {}"));
        assert!(!has_property_test("fn b(x: i32) {}"));
    }
}
