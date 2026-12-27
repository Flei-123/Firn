// SPDX-License-Identifier: MPL-2.0
//! The command line of `check`: the options of a build (`parse_args`), minus
//! those that write a file, for one or more root files.

use std::process::Command;

use crate::{config, driver_error, Emit, Options};

const WRITES_A_FILE: [&str; 6] = ["-o", "--emit=", "--lock", "--header", "--def", "--deps-out"];

pub fn run(args: &[String]) -> i32 {
    let suffix = format!(".{}", config::FILE_EXT);
    let files = args.iter().filter(|a| !a.starts_with('-') && a.ends_with(&suffix)).count();
    // One process per root file: the registries of a compilation (generics,
    // gc classes, warnings, cache inputs) belong to exactly one of them.
    if files > 1 {
        return each_file(args, &suffix);
    }
    match options(args) {
        Ok(opts) => crate::run_and_report(&opts),
        Err(e) => {
            driver_error!("{}", e);
            eprintln!("note: '{} --help' shows the options", config::compiler_name());
            2
        }
    }
}

fn options(args: &[String]) -> Result<Options, String> {
    if let Some(a) = args.iter().find(|a| writes_a_file(a)) {
        return Err(format!("'check' writes no output file, so it takes no '{}'", a));
    }
    let mut opts = crate::parse_args(args)?;
    opts.emit = Emit::Check;
    Ok(opts)
}

fn writes_a_file(arg: &str) -> bool {
    // `--locked` only reads the lock file.
    arg != "--locked" && WRITES_A_FILE.iter().any(|p| arg.starts_with(p))
}

fn each_file(args: &[String], suffix: &str) -> i32 {
    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(e) => {
            driver_error!("cannot find the compiler itself: {}", e);
            return 2;
        }
    };
    let is_file = |a: &&String| !a.starts_with('-') && a.ends_with(suffix);
    let mut worst = 0;
    for file in args.iter().filter(is_file) {
        let one = args.iter().filter(|a| !is_file(a) || *a == file);
        match Command::new(&exe).arg("check").args(one).status() {
            Ok(status) => worst = worst.max(status.code().unwrap_or(2)),
            Err(e) => {
                driver_error!("cannot run the compiler on '{}': {}", file, e);
                return 2;
            }
        }
    }
    worst
}
