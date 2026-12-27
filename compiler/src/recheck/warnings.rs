// SPDX-License-Identifier: MPL-2.0
//! The warnings of the last full check. A partial one reports those of the unchanged
//! declarations again, next to the ones it finds itself.

use super::codec::{Reader, Writer};
use super::edit::Full;
use super::session::Found;
use super::state::Place;
use crate::diag::Span;

pub(crate) type Warning = (Span, String);

pub(super) struct Stored {
    pub home: Place,
    /// `line` counts from the start of the declaration
    span: Span,
    /// comes from an analysis of the whole program and not from the one of its function
    pub is_global: bool,
    message: String,
}

impl Stored {
    /// The warning, for a declaration that starts at `line` now.
    pub fn at_line(&self, line: u32) -> Warning {
        (Span { line: self.span.line + line, ..self.span }, self.message.clone())
    }
}

/// In the order of the source, each one once.
pub(super) fn sort(warnings: &mut Vec<Warning>) {
    warnings.sort_by(|(a, x), (b, y)| (a.file, a.line, a.col, a.len, x).cmp(&(b.file, b.line, b.col, b.len, y)));
    warnings.dedup();
}

/// `home_of` finds the declaration around a place and the line it starts in.
/// `None` for a warning outside of any declaration.
pub(super) fn write(found: &Found, home_of: impl Fn(Span) -> Option<(Place, u32)>, out: &mut Writer) -> Option<()> {
    out.length(found.warnings.len());
    for (span, message) in &found.warnings {
        let (home, line) = home_of(*span)?;
        out.number(home.file.into());
        out.number(home.item.into());
        out.number((span.line - line).into());
        out.number(span.col.into());
        out.number(span.len.into());
        out.byte(u8::from(found.global_warnings.contains(message)));
        out.text(message);
    }
    Some(())
}

pub(super) fn read(r: &mut Reader) -> Option<Stored> {
    let home = Place { file: r.small()?, item: r.small()? };
    let span = Span { file: home.file, line: r.small()?, col: r.small()?, len: r.small()? };
    Some(Stored { home, span, is_global: r.byte()? != 0, message: r.text()?.to_string() })
}

pub(super) const GLOBAL_CHANGED: Full = "a warning about the whole program is in a function that changed";
