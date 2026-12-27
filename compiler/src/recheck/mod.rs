// SPDX-License-Identifier: MPL-2.0
//! `check` after a small change: only the changed functions are checked again,
//! every other one takes part with its declaration and with what the last full
//! check found out about it. README.md in this folder explains the parts.

mod codec;
mod session;
mod split;
mod state;
mod tokens;

pub(crate) use codec::{Reader, Writer};
pub(crate) use session::{
    check_starts, each_other_function, fact, fact_of, missed_function, missed_name, note, note_functions, noting, other_functions, partial, passed,
    reached, want_body, want_full, want_template, was_lowered, Topic,
};
