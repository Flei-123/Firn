// SPDX-License-Identifier: MPL-2.0
//! Answers a check whose program differs in a few places from the last one that
//! was checked in full.

use super::driver::{Answer, Job};
use super::renewed::{Renewed, Translation};
use super::edit::{self, Full};
use super::plan::Plan;
use super::split::split;
use super::state::State;
use super::store::Slot;
use super::view::Edit;
use crate::cacheextras::Extras;
use crate::cachemanifest;
use crate::diag::Diags;
use crate::disk::Seen;
use crate::fx::{HashMap, HashSet};
use crate::keyhash::digest_hex;
use crate::modules::LibraryDirs;
use crate::package_world::{self, World};
use crate::userfiles::is_runtime;
use crate::{buildcache, Options};
use std::path::Path;
use std::rc::Rc;

pub(crate) struct Edited<'a> {
    pub slot: Slot<'a>,
    pub opts: &'a Options,
    pub world: &'a World,
    /// the root file as it was named on the command line
    pub root: &'a Path,
    /// what the program is made of now
    pub seen: Vec<Seen>,
}

impl Edited<'_> {
    /// The exit code, or `None` if only a full check can tell.
    pub(crate) fn check(self) -> Option<i32> {
        match self.answer() {
            Ok((answer, plan)) => {
                answer.warnings.into_iter().for_each(|(span, msg)| answer.errors.warn(span, msg));
                if answer.errors.has_errors() {
                    return Some(crate::report(&answer.errors));
                }
                self.store(plan.state());
                buildcache::log("partial check");
                // The process ends now, so freeing the plan and its state only costs time.
                std::mem::forget(plan);
                Some(0)
            }
            Err(why) => {
                buildcache::log(&format!("full check: {why}"));
                None
            }
        }
    }

    /// The changed functions, translated for a build.
    pub(crate) fn translate(&self) -> Result<Translation, Full> {
        let (answer, plan) = self.answer()?;
        let Answer { errors, warnings, module, lost_instance } = answer;
        if !errors.has_errors() {
            plan.builds()?;
            if lost_instance {
                return Err("an instance of a generic may no longer be part of the program");
            }
        }
        if errors.has_errors() {
            warnings.into_iter().for_each(|(span, msg)| errors.warn(span, msg));
            return Ok(Translation::Failed(crate::report(&errors)));
        }
        let module = module.ok_or("the front end gave no module")?;
        Ok(Translation::Done(Renewed { module, plan, messages: errors, warnings }))
    }

    /// The build goes on with what `translate` found.
    pub(crate) fn accept(&self, renewed: &Renewed) {
        self.record_inputs(renewed.plan.state());
        renewed.warnings.iter().for_each(|(span, msg)| renewed.messages.warn(*span, msg.clone()));
    }

    /// The result for the edited program is stored under `key`: the next run finds it.
    pub(crate) fn finished(&self, key: &str) {
        cachemanifest::store_seen(self.slot.dir, self.slot.key, key, &self.seen);
    }

    fn answer(&self) -> Result<(Answer, Plan), Full> {
        let state = Rc::new(self.slot.load().ok_or("there is no state of a full check")?);
        let inputs = Extras::parse(&state.inputs).ok_or("the stored state is damaged")?;
        if !inputs.deps_hold() {
            return Err("a file or variable the program reads while it is compiled changed");
        }
        let mut job = Job::new(self.opts, self.world, self.root, &state);
        let mut edits = HashMap::default();
        let mut demands: Vec<HashSet<String>> = state.files.iter().map(|f| f.demands.iter().cloned().collect()).collect();
        let all = |demands: &[HashSet<String>]| demands.iter().flatten().cloned().collect::<HashSet<String>>();
        let before = all(&demands);
        let libraries = LibraryDirs::find();
        for (file, text) in self.edited_files(&state)? {
            let edit = self.edit(&state, file, &text)?;
            let is_library = libraries.holds(Path::new(&state.files[file as usize].path));
            let now = crate::demands::of(&text, &edit.toks, file == 0, is_library);
            demands[file as usize] = now.into_iter().map(str::to_string).collect();
            edits.insert(file, edit);
            job.texts.insert(file, text);
        }
        if all(&demands) != before {
            return Err("the edit makes the compiler load other modules");
        }
        let mut plan = Plan::new(state.clone(), edits)?;
        let answer = job.run(&mut plan)?;
        buildcache::log(&format!("rechecked {} functions", plan.open_count()));
        Ok((answer, plan))
    }

    /// Number and text of the files that are not as in the last full check. That one can be older
    /// than the last result: partial checks do not move the state.
    fn edited_files(&self, state: &State) -> Result<Vec<(u32, String)>, Full> {
        let digests = self.digests();
        let mut out = Vec::new();
        for (i, f) in state.files.iter().enumerate() {
            let now = match digests.get(&f.path) {
                Some(now) => now,
                None if is_runtime(Path::new(&f.path)) => continue,
                None => return Err("the program is made of other files"),
            };
            if **now != f.digest {
                let text = std::fs::read_to_string(&f.path).map_err(|_| "an edited file cannot be read")?;
                // It can change again while this runs.
                if digest_hex(text.as_bytes()) != **now {
                    return Err("a file changed during the check");
                }
                out.push((i as u32, text));
            }
        }
        Ok(out)
    }

    /// By the path a source file has in messages.
    fn digests(&self) -> HashMap<String, &String> {
        let cwd = package_world::cwd();
        let files = self.seen.iter().filter_map(|s| match s {
            Seen::File { path, sha } => Some((package_world::build_path(path, &cwd), sha)),
            Seen::Probe { .. } => None,
        });
        files.collect()
    }

    fn edit(&self, state: &State, file: u32, text: &str) -> Result<Edit, Full> {
        let stored = &state.files[file as usize];
        let mut dg = Diags::new(&stored.path, text);
        let toks = Rc::new(crate::lexer::lex_file(text, file, &mut dg));
        let imports = crate::modules::imports_in(&toks).into_iter().map(|(path, _)| path.join("."));
        if !imports.eq(stored.imports.iter().map(|(name, _)| name.clone())) {
            return Err("an import changed");
        }
        if crate::gcfree::enabled() && crate::gcfree::first_forbidden(&toks).is_some() {
            return Err("the edit uses what '--no-gc' forbids");
        }
        match split(&toks).filter(|_| !dg.has_errors()) {
            Some(items) => edit::compare(state, file, toks, items),
            None => Ok(Edit::broken(toks)),
        }
    }

    /// The next check of the same text is answered at once.
    fn store(&self, state: &State) {
        if buildcache::tainted() {
            return;
        }
        self.record_inputs(state);
        let key = self.key();
        if crate::check::verdict::store(self.slot.dir, &key) {
            self.finished(&key);
        }
    }

    fn record_inputs(&self, state: &State) {
        if let Some(inputs) = Extras::parse(&state.inputs) {
            inputs.deps.into_iter().for_each(buildcache::record);
        }
    }

    /// Names the edited program in the cache.
    pub(crate) fn key(&self) -> String {
        buildcache::program_key(self.slot.key, &self.seen)
    }
}
