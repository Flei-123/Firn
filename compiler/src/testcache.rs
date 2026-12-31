// SPDX-License-Identifier: MPL-2.0
//! `--test` does not run again what cannot have another outcome (docs/TESTRUNNER.md).
//!
//! A green run is remembered under the digest of its test binary, together
//! with what it printed. The same binary again prints that and runs nothing.
//! Only for tests that reach no outside resource but the console: a file, the
//! clock or a socket can change the outcome while the binary stays the same.
//! The records live in the build cache, which also prunes them.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use crate::buildcache;
use crate::keyhash::digest_hex;

const MAX_REPORT: usize = 1 << 20;

static ALL: AtomicBool = AtomicBool::new(false);
static PURE: AtomicBool = AtomicBool::new(false);
static BUILD: Mutex<Option<(PathBuf, String)>> = Mutex::new(None);

/// `--test-all`: run everything, whatever is on record.
pub(crate) fn run_all() {
    ALL.store(true, Ordering::Relaxed);
}

/// The build that is under way: its cache directory and key.
pub(crate) fn arm(dir: &Path, key: &str) {
    *lock() = Some((dir.to_path_buf(), key.to_string()));
}

/// The effect analysis found no outside access in any test.
pub(crate) fn set_pure() {
    PURE.store(true, Ordering::Relaxed);
}

/// Before anything is linked: prints the report of the last green run of this
/// very build, if there is one.
pub(crate) fn replay_build(dir: &Path, key: &str) -> bool {
    let digest = std::fs::read_to_string(record(dir, key, "tk"));
    !ALL.load(Ordering::Relaxed) && digest.is_ok_and(|d| replay(dir, &d))
}

/// Runs the test binary, or replays it; returns the exit code.
pub(crate) fn run(exe: &Path) -> std::io::Result<i32> {
    let build = lock().clone().filter(|_| PURE.load(Ordering::Relaxed) && !buildcache::tainted());
    let Some((dir, key)) = build else { return plain(exe) };
    let digest = digest_hex(&std::fs::read(exe)?);
    // the same binary out of other sources (a comment changed) is the same test
    buildcache::write_atomic(&dir, &record(&dir, &key, "tk"), digest.as_bytes());
    if !ALL.load(Ordering::Relaxed) && replay(&dir, &digest) {
        return Ok(0);
    }
    let (code, report) = captured(exe)?;
    if code == 0 && report.len() <= MAX_REPORT {
        buildcache::write_atomic(&dir, &record(&dir, &digest, "tg"), &report);
    }
    Ok(code)
}

fn lock() -> std::sync::MutexGuard<'static, Option<(PathBuf, String)>> {
    BUILD.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn record(dir: &Path, name: &str, kind: &str) -> PathBuf {
    buildcache::objects_dir(dir).join(format!("{}.{}", name, kind))
}

fn replay(dir: &Path, digest: &str) -> bool {
    let path = record(dir, digest, "tg");
    let Ok(report) = std::fs::read(&path) else { return false };
    buildcache::touch(&path);
    let mut out = std::io::stdout().lock();
    if out.write_all(&report).and_then(|()| out.flush()).is_err() {
        return false;
    }
    eprintln!("firnc: unchanged since the last green run, not run again (--test-all runs it)");
    true
}

fn exit_code(status: std::process::ExitStatus) -> i32 {
    status.code().unwrap_or(70)
}

fn plain(exe: &Path) -> std::io::Result<i32> {
    Command::new(exe).status().map(exit_code)
}

/// Passes the output through as it arrives and keeps a copy.
fn captured(exe: &Path) -> std::io::Result<(i32, Vec<u8>)> {
    let mut child = Command::new(exe).stdout(Stdio::piped()).spawn()?;
    let mut report = Vec::new();
    if let Some(mut pipe) = child.stdout.take() {
        let mut out = std::io::stdout().lock();
        let mut chunk = [0u8; 4096];
        loop {
            let n = pipe.read(&mut chunk)?;
            if n == 0 {
                break;
            }
            out.write_all(&chunk[..n])?;
            out.flush()?;
            if report.len() <= MAX_REPORT {
                report.extend_from_slice(&chunk[..n]);
            }
        }
    }
    Ok((exit_code(child.wait()?), report))
}
