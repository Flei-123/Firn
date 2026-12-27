// SPDX-License-Identifier: MPL-2.0
//! `check` after a small change: only the changed functions are checked again,
//! every other one takes part with its declaration and with what the last full
//! check found out about it. README.md in this folder explains the parts.

mod codec;
mod cycles;
mod driver;
mod edit;
mod edited;
mod names;
mod plan;
mod session;
mod split;
mod state;
mod store;
mod tokens;
mod verify;
mod view;

pub(crate) use codec::{Reader, Writer};
pub(crate) use edited::Edited;
pub(crate) use store::{can_follow, listen, remember, Slot};
pub(crate) use session::{
    check_starts, doubt, each_other_function, fact, fact_of, keep_warning, left_out, missed_function, missed_name, note, note_functions, noting, other_functions, parsed, partial, passed,
    reached, want_body, want_full, want_template, was_lowered, Topic,
};
