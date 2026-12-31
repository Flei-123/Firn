// SPDX-License-Identifier: MPL-2.0
//! The merged program names a library function `module__name`; the module part
//! is only known after loading, so the generated text looks it up.

use std::collections::HashSet;

use crate::ast::Program;
use crate::fx::HashMap;

const FUNCTIONS: [&str; 18] = [
    "prop_config", "prop_run", "prop_int", "prop_uint", "prop_bool", "prop_f32", "prop_f64", "prop_char",
    "prop_str", "prop_list_begin", "prop_list_more", "prop_variant", "prop_text", "prop_mark", "prop_rewind",
    "prop_show_on", "prop_show_off", "prop_reject",
];

pub(super) struct Library {
    names: HashMap<&'static str, String>,
}

impl Library {
    pub(super) fn find(prog: &Program, user_files: &HashSet<u32>) -> Result<Library, String> {
        let mut names = HashMap::default();
        for short in FUNCTIONS {
            let suffix = format!("__{short}");
            let found = prog
                .funcs
                .iter()
                .find(|f| !user_files.contains(&f.span.file) && (f.name == short || f.name.ends_with(&suffix)));
            let Some(f) = found else {
                return Err(format!("property tests: 'lib/std/prop/' is incomplete, '{short}' is missing"));
            };
            names.insert(short, f.name.clone());
        }
        Ok(Library { names })
    }

    pub(super) fn name(&self, short: &str) -> &str {
        self.names.get(short).map_or("__prop_unknown", String::as_str)
    }
}
