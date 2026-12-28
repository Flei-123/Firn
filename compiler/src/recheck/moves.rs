// SPDX-License-Identifier: MPL-2.0
//! Where the declarations of the edited files went. An unchanged one moves as a
//! whole, so all lines in it move by the same distance.

use crate::fx::HashMap;

pub(super) struct Start {
    pub line: u32,
    pub col: u32,
    /// the line it starts in now; `None`: it is gone
    pub now: Option<u32>,
}

pub(crate) struct Moves {
    /// per edited file, in source order
    pub(super) files: HashMap<u32, Vec<Start>>,
}

impl Moves {
    pub fn is_edited(&self, file: u32) -> bool {
        self.files.contains_key(&file)
    }

    /// The line of a place of the last full check now; `None` if its declaration is gone.
    pub fn line(&self, file: u32, line: u32, col: u32) -> Option<u32> {
        let Some(starts) = self.files.get(&file) else { return Some(line) };
        match starts.partition_point(|s| (s.line, s.col) <= (line, col)).checked_sub(1) {
            None => Some(line),
            Some(at) => Some(starts[at].now? + (line - starts[at].line)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_move_with_their_declaration() {
        let start = |line, col, now| Start { line, col, now };
        let starts = vec![start(3, 1, Some(5)), start(7, 1, None), start(9, 1, Some(9)), start(9, 20, Some(11))];
        let moves = Moves { files: [(2, starts)].into_iter().collect() };
        assert_eq!(moves.line(1, 4, 1), Some(4), "another file");
        assert_eq!(moves.line(2, 1, 1), Some(1), "in front of all declarations");
        assert_eq!(moves.line(2, 4, 9), Some(6));
        assert_eq!(moves.line(2, 8, 1), None);
        assert_eq!(moves.line(2, 9, 19), Some(9));
        assert_eq!(moves.line(2, 10, 1), Some(12));
    }
}
