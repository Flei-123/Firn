// SPDX-License-Identifier: GPL-2.0-only
//! Passes over the finished assembler text. See README.md.

mod cold;
mod flags;
mod leaf;
mod pairs;
mod spill;

pub(crate) use pairs::VOLATILE;

pub(crate) fn finish(text: &str) -> String {
    let text = cold::park_checks(&spill::reuse_stored_value(text));
    pairs::join(&flags::drop_repeated_compares(&leaf::strip_leaf_frames(&text)))
}
