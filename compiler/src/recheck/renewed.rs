// SPDX-License-Identifier: MPL-2.0
//! The result of a partial run for a build (`rebuild/`): the functions it
//! translated again, and what became of all others since the last full build.

use super::moves::Moves;
use super::plan::Plan;
use super::state::Function;
use super::warnings::Warning;
use crate::diag::Diags;
use crate::fir::Module;

pub(crate) enum Translation {
    /// There were errors, they are printed; the exit code.
    Failed(i32),
    Done(Renewed),
}

pub(crate) struct Renewed {
    pub module: Module,
    /// names the edited program in the cache
    pub key: String,
    pub(super) plan: Plan,
    pub(super) messages: Diags,
    pub(super) warnings: Vec<Warning>,
}

impl Renewed {
    fn function(&self, name: &str) -> Option<(u32, &Function)> {
        let state = self.plan.state();
        let number = state.function(name)?;
        Some((number as u32, &state.functions[number]))
    }

    /// Place of a function in the program of the last full build.
    pub fn order_of(&self, name: &str) -> Option<u32> {
        Some(self.function(name)?.1.order)
    }

    pub fn is_gone(&self, name: &str) -> bool {
        self.function(name).is_some_and(|(number, _)| self.plan.is_gone(number))
    }

    pub fn moves(&self) -> Moves {
        self.plan.moves()
    }

    /// Where the line a function is declared in is now.
    pub fn declared_now(&self, name: &str, file: u32, line: u32) -> Option<u32> {
        if !self.plan.is_edited(file) {
            return Some(line);
        }
        let home = self.function(name)?.1.home.filter(|h| h.file == file)?;
        self.plan.line_in(home, line)
    }
}
