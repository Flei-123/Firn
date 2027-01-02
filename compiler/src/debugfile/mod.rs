// SPDX-License-Identifier: MPL-2.0
//! `--debug-file`: DWARF, symbols and (x86-64 Linux) the panic call stack
//! table go into `<program>.debug`; the program keeps a build ID that names
//! the one file that belongs to it.

mod image;
mod stack_table;

use crate::buildcache::LinkInfo;
use std::path::{Path, PathBuf};
use std::process::Command;

pub(crate) const SUFFIX: &str = ".debug";

pub(crate) struct Job<'a> {
    pub asm: &'a str,
    /// where the finished program is written before it is renamed
    pub staged: &'a Path,
    /// the final program path; the debug file is named after it
    pub program: &'a Path,
    pub link: &'a LinkInfo,
    /// assembles `asm` into the object file
    pub assemble: &'a dyn Fn(&str, &Path) -> Result<(), i32>,
    pub link_with: &'a dyn Fn(&Path, &Path, &LinkInfo, &[String]) -> Result<(), i32>,
}

/// Scratch files of one job, removed however it ends.
struct Scratch([PathBuf; 2]);

impl Drop for Scratch {
    fn drop(&mut self) {
        for file in &self.0 {
            let _ = std::fs::remove_file(file);
        }
    }
}

pub(crate) fn build(job: &Job) -> Result<(), i32> {
    let scratch = Scratch([job.staged.with_extension("dbgobj"), job.staged.with_extension("dbgfull")]);
    let [obj, full] = &scratch.0;
    let debug = debug_path(job.program);
    let external = stack_table::supported() && stack_table::present(job.asm);
    let marked = if external { stack_table::mark(job.asm) } else { job.asm.to_string() };
    (job.assemble)(&marked, obj)?;
    (job.link_with)(obj, full, job.link, &[])?;
    let first = read(full)?;
    let id = crate::keyhash::digest_hex(&first);
    let mut link = job.link.clone();
    let mut table = None;
    if external {
        let found = stack_table::extract(&first).map_err(fail)?;
        (job.assemble)(&stack_table::externalize(job.asm, &found, &id), obj)?;
        // The table's room is writable: page aligned segments, as with statics.
        link.statics = true;
        table = Some(found);
    }
    // Program and debug file come out of the same link, so every address agrees.
    (job.link_with)(obj, job.staged, &link, &[format!("--build-id=0x{id}")])?;
    objcopy(&["--only-keep-debug".as_ref(), job.staged.as_os_str(), debug.as_os_str()])?;
    if let Some(t) = &table {
        stack_table::append(&debug, t, &id).map_err(fail)?;
    }
    let mut debuglink = std::ffi::OsString::from("--add-gnu-debuglink=");
    debuglink.push(&debug);
    objcopy(&["--strip-all".as_ref(), job.staged.as_os_str()])?;
    objcopy(&[debuglink.as_os_str(), job.staged.as_os_str()])
}

pub(crate) fn debug_path(program: &Path) -> PathBuf {
    let mut name = program.as_os_str().to_os_string();
    name.push(SUFFIX);
    PathBuf::from(name)
}

fn read(path: &Path) -> Result<Vec<u8>, i32> {
    std::fs::read(path).map_err(|e| fail(format!("cannot read '{}': {e}", path.display())))
}

fn fail(message: String) -> i32 {
    crate::driver_error!("--debug-file: {}", message);
    2
}

/// `objcopy` of the same binutils as the linker (`ld` -> `objcopy`).
fn objcopy(args: &[&std::ffi::OsStr]) -> Result<(), i32> {
    let linker = crate::target::active().linker();
    let tool = format!("{}objcopy", linker.strip_suffix("ld").unwrap_or(""));
    match Command::new(&tool).args(args).status() {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => Err(fail(format!("'{tool}' failed ({s})"))),
        Err(e) => Err(fail(format!("cannot run '{tool}': {e} (binutils installed?)"))),
    }
}
