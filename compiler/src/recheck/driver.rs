// SPDX-License-Identifier: MPL-2.0
//! Runs the front end over the open part of a program until nothing is missing
//! and no fact changes any more.

use super::edit::Full;
use super::plan::Plan;
use super::session::{self, Found, Wants};
use super::state::State;
use crate::diag::{Diags, Span};
use crate::fir::Module;
use crate::frontend::{self, Lowered, Stop};
use crate::fx::HashMap;
use crate::modules::SourceFile;
use crate::package_world::World;
use crate::timings::Timings;
use crate::userfiles::is_runtime;
use crate::Options;
use std::path::{Path, PathBuf};

/// A changed function deep in the program needs two or three rounds.
const MOST_ROUNDS: usize = 16;

/// The messages of a full check, and the functions the last run translated.
pub(super) struct Answer {
    pub errors: Diags,
    pub warnings: Vec<(Span, String)>,
    pub module: Option<Module>,
    /// some of the instances the last full check made are perhaps no longer used
    pub lost_instance: bool,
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

struct Round {
    errors: Diags,
    found: Found,
    wants: Wants,
    module: Option<Module>,
}

impl Job<'_> {
    pub fn new<'a>(opts: &'a Options, world: &'a World, path: &'a Path, state: &State) -> Job<'a> {
        let path_of = |file: u32| PathBuf::from(&state.files[file as usize].path);
        let imports = |i: usize| state.files[i].imports.iter().map(|(name, file)| (name.clone(), path_of(*file))).collect();
        let file = |i: usize| SourceFile { id: i as u32, path: path_of(i as u32), src: String::new(), imports: imports(i) };
        let files = (0..state.files.len()).map(file).collect();
        Job { opts, world, path, files, texts: HashMap::default() }
    }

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
        if plan.is_broken() {
            return self.syntax_errors(plan);
        }
        for _ in 0..MOST_ROUNDS {
            let Round { errors, found, wants, module } = self.round(plan, self.messages())?;
            if plan.grant(&wants)? || plan.spread(&found)? {
                continue;
            }
            if !wants.is_empty() {
                return Err("a declaration that is needed cannot be added");
            }
            plan.is_covered(&found, errors.has_errors())?;
            return match wants.doubt.filter(|_| errors.has_errors()) {
                Some(why) => Err(why),
                None => {
                    let warnings = plan.warnings(&found, errors.has_errors())?;
                    let answer = self.answer(errors, warnings)?;
                    Ok(Answer { module, lost_instance: plan.lost_an_instance(&found), ..answer })
                }
            };
        }
        Err("it takes too many rounds")
    }

    /// The files that did not change have none, and nothing behind the parser runs.
    fn syntax_errors(&self, plan: &Plan) -> Result<Answer, Full> {
        let mut dg = self.messages();
        for (&file, text) in &self.texts {
            crate::lexer::lex_file(text, file, &mut dg);
        }
        let Round { errors, found, .. } = self.round(plan, dg)?;
        match found.is_parsed || !errors.has_errors() {
            true => Err("the edited file cannot be cut into declarations"),
            false => self.answer(errors, found.warnings),
        }
    }

    /// The text of the embedded runtime is not at hand here, so no message can show a line of it.
    fn answer(&self, errors: Diags, warnings: Vec<(Span, String)>) -> Result<Answer, Full> {
        let is_there = |span: Span| self.files.get(span.file as usize).is_some_and(|f| is_runtime(&f.path));
        let shows_runtime = errors.spans().chain(warnings.iter().map(|w| w.0)).any(is_there);
        match shows_runtime {
            true => Err("a message shows the embedded runtime"),
            false => Ok(Answer { errors, warnings, module: None, lost_instance: false }),
        }
    }

    fn round(&self, plan: &Plan, mut dg: Diags) -> Result<Round, Full> {
        let mut left_out = Vec::with_capacity(self.files.len());
        for f in &self.files {
            let (tokens, lacking) = plan.tokens(f.id).ok_or("the stored state is damaged")?;
            crate::token_cache::preset(f.id, tokens);
            left_out.push(lacking);
        }
        let names = self.files.iter().map(|f| f.path.display().to_string()).collect();
        crate::dwarf::reset(names, !self.opts.optimize);
        session::begin(Some(plan.partial(left_out)));
        let input = frontend::Input { opts: self.opts, files: &self.files, world: self.world, path: self.path };
        let front = frontend::run(&input, &mut dg, &mut Timings::new(false));
        let (found, wants) = session::end();
        let module = match front {
            Ok(Lowered { prog, info, module }) => {
                // The process ends soon, so freeing the program only costs time.
                std::mem::forget((prog, info));
                Some(module)
            }
            Err(Stop::Errors) => None,
            Err(Stop::Exit(_)) => return Err("the front end stopped on its own"),
        };
        Ok(Round { errors: dg, found, wants, module })
    }
}
