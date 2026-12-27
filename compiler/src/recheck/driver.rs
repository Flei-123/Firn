// SPDX-License-Identifier: MPL-2.0
//! Runs the front end over the open part of a program until nothing is missing
//! and no fact changes any more.

use super::edit::Full;
use super::plan::Plan;
use super::session::{self, Wants};
use crate::diag::Diags;
use crate::frontend::{self, Stop};
use crate::fx::HashMap;
use crate::modules::SourceFile;
use crate::package_world::World;
use crate::timings::Timings;
use crate::Options;
use std::path::Path;

/// A changed function deep in the program needs two or three rounds.
const MOST_ROUNDS: usize = 16;

pub(super) enum Answer {
    Green,
    /// the messages of a full check
    Red(Diags),
}

pub(super) struct Job<'a> {
    pub opts: &'a Options,
    pub world: &'a World,
    /// the root file as it was named on the command line
    pub path: &'a Path,
    /// without their text
    pub files: Vec<SourceFile>,
    /// new texts of the edited files
    pub texts: HashMap<u32, String>,
}

impl Job<'_> {
    fn messages(&self) -> Diags {
        let mut dg = Diags::nameless();
        for f in &self.files {
            let name = f.path.display().to_string();
            match self.texts.get(&f.id) {
                Some(text) => dg.add_file(&name, text),
                None => dg.add_file_on_disk(&name),
            };
        }
        dg
    }

    pub fn run(&self, plan: &mut Plan) -> Result<Answer, Full> {
        for _ in 0..MOST_ROUNDS {
            let mut left_out = Vec::with_capacity(self.files.len());
            for f in &self.files {
                let (tokens, lacking) = plan.tokens(f.id).ok_or("the stored state is damaged")?;
                crate::token_cache::preset(f.id, tokens);
                left_out.push(lacking);
            }
            let mut dg = self.messages();
            let names = self.files.iter().map(|f| f.path.display().to_string()).collect();
            crate::dwarf::reset(names, !self.opts.optimize);
            session::begin(Some(plan.partial(left_out)));
            let input = frontend::Input { opts: self.opts, files: &self.files, world: self.world, path: self.path };
            let front = frontend::run(&input, &mut dg, &mut Timings::new(false));
            let (found, wants) = session::end();
            if let Err(Stop::Exit(_)) = front {
                return Err("the front end stopped on its own");
            }
            // The process ends soon, so freeing the program only costs time.
            std::mem::forget(front);
            if plan.grant(&wants)? || plan.spread(&found)? {
                continue;
            }
            return answer(dg, &wants);
        }
        Err("it takes too many rounds")
    }
}

fn answer(dg: Diags, wants: &Wants) -> Result<Answer, Full> {
    if !wants.is_empty() {
        return Err("a declaration that is needed cannot be added");
    }
    match (dg.has_errors(), wants.doubt) {
        (true, Some(why)) => Err(why),
        (true, None) => Ok(Answer::Red(dg)),
        (false, _) => Ok(Answer::Green),
    }
}
