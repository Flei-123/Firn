# Firn toolchain: install once, `firn update` forever

## Layout
```
~/.firn  (Windows: %LOCALAPPDATA%\firn, FIRN_HOME overrides)
  versions/<X.Y.Z>/{bin/firnc, bin/firn, lib/, src/ (bin/*.fi: firnc1.fi + links into lib/firnc1), VERSION, PLATFORM, COMMIT, .ready}
  current -> versions/<X.Y.Z>     (Windows: current.txt)
  bin/firn, bin/firnc             shims (symlinks to current/bin/firn; argv[0] "firnc" = proxy)
  config                          url=, channel=, pin=, floor=, previous=
  projects                        firn.toolchain files seen by the shims
```
`firnc` finds `lib/` next to itself (`<exe>/../lib`), so every version carries its own library.
The object cache key already hashes the compiler binary (`compiler/src/buildcache.rs` `base_hasher`, field `compiler`), so an upgrade never reuses stale objects.

## Commands (`tools/toolchain/firn_main.fi`, library `lib/toolchain/`)
| command | does |
|---|---|
| `firn install [VER] [--channel C] [--force]` | download, verify, selftest, install; switches when it is the first or the latest |
| `firn update` (alias `firn upgrade`) | newest of the channel; prints `OLD → NEW` and the `What's new:` line (commit subject from the manifest); no-op when pinned; lists projects whose pin is older |
| `firn update --pin VER` / `--unpin` | hold / release a version |
| `firn list`, `firn use VER`, `firn version`, `firn doctor` | inspect / switch / check (PATH, shims, selftest) |
| `firn prune [--keep N] [--dry-run] [--repos FILE]` | delete installed versions except `current`, the N newest (default 3), the config pin and every version named by a `firn.toolchain` in the working directory, in `~/.firn/projects` or in a registry file (default `tools/pin/repos.txt` of the working directory) |
| `firn channel URL [NAME]` | channel address (`file://`, `http://`, `https://`) |
| `firn build ARGS`, `firn run FILE ARGS` | pass-through to the chosen `firnc` |

Toolchain choice: `FIRN_TOOLCHAIN=VER` > nearest `firn.toolchain` upwards from the cwd (`firn 0.1.5123` exact, `firn >=0.1.5000` range, highest installed match, current preferred) > `current`.
`firn.toolchain` is a separate file (like `rust-toolchain`), not a `firn.package` key: both compilers' manifest parsers stay untouched and old compilers keep reading new manifests.

## Updating
Like `pip install -U`: `firn update` (same as `firn upgrade`) asks the channel in `~/.firn/config` (`url=`, `channel=`) for its newest release and installs it next to the old ones (`versions/<X.Y.Z>`, atomic, selftest, rollback). Output: `0.1.5152 → 0.1.5268`, `What's new: <subject>`.
- Channels: `nightly` (every publish, default on the server), `stable` (needs a green gate stamp). Switch: `firn channel URL [NAME]`, or per call `firn update --channel stable`.
- Pinning: `firn update --pin 0.1.5152` installs and holds that version (later `firn update` only prints the pin); `firn update --unpin` releases it. Per project: `firn.toolchain` (`firn 0.1.5152` or `firn >=0.1.5000`).
- `--force` reinstalls / allows going below the floor; `firn prune --keep 3 --dry-run` shows which old versions would go.
- A client older than the alias only knows `firn upgrade`; use that once to get the new client.
- Server release: `bash tools/release/publish.sh --channel nightly` from a clean checkout of main (builds `firnc` with `heavy`, version `0.1.<commit count>`, refuses a version that is not newer, writes `manifest.json` last). Normally nobody runs it: see Nightly.

## Nightly (automatic publish)
`firn-nightly.timer` (03:30 Europe/Vienna, `tools/release/nightly/`, installed by `tools/release/nightly/install.sh`) runs `nightly.sh`: `git fetch origin`, stop if `origin/main` is not newer than the nightly channel, fresh `mktemp` worktree, `heavy` builds of `firnc` (Linux and `x86_64-pc-windows-gnu`), gates (`cargo test --release`, fixpoint stages, smoke program, `tools/toolchain/run.sh` with the Windows archive checks), and only when all are green `publish.sh --channel nightly` for linux-x86_64 and windows-x86_64, retention (`FIRN_NIGHTLY_KEEP`, default 14 versions), then `firn update` on the server. Red gate: nothing is published. Either way `reports/nightly-<date>.md` is written (commit, version, tail of the failing log); logs: `/root/jarvis/data/firn-nightly/logs`. Manual run: `systemctl start firn-nightly.service`. Worktree and temp directories are removed on exit.

## Windows
- Archive `firn-<ver>-windows-x86_64.zip` (same publish): `bin\firn.exe` (the `firn` driver: project and toolchain commands, the same source as on Linux, `firnc --target=x86_64-windows tools/toolchain/firn_main.fi`), `bin\firnc.exe`, `bin\firnfmt.exe`, `templates\` (for `firn new`), MinGW `as.exe`/`ld.exe` + DLLs (cached download, `tools/release/windows/fetch_binutils.sh`; only `-c` and `--shared` use them, executables are written by `compiler/src/pe_image.rs`, `FIRN_USE_AS=1` forces binutils), `lib\`, `vscode-firn-*.vsix`, `licenses\`, `install.ps1`, `INSTALL.cmd`.
- Channel over HTTPS: `https://playground.fleitec.com/firn` (NPM `location /firn/` -> `firn-channels.service`, port 8111, `tools/release/channels/`; only NPM may reach the port). No new domain: `firn.fleitec.com` does not resolve.
- Install: `irm https://playground.fleitec.com/firn/install.ps1 | iex` or unzip the archive and run `INSTALL.cmd`. It installs into `%LOCALAPPDATA%\firn` (`-Destination`, `-Channel`, `-Url`, `-SkipExtension`), puts `bin` on the user `PATH`, removes a stale user variable `FIRNLIB` from the old kit (each version carries its own `lib`) and installs the VS Code extension.
- `firn update` on Windows: manifest and archive over HTTPS, size + SHA-256, unpack, selftest with the staged `firnc.exe`, `current.txt` switched, then the shims (`bin\firn.exe`, `bin\firnc.exe`) are replaced from the new version: the running `firn.exe` is renamed to `firn.exe.old` (allowed while it runs), the new file copied, the `.old` files are deleted by the next call, together with the `firn.cmd` / `firn.ps1` scripts of earlier releases (PowerShell preferred them over `firn.exe`).
- Checked on HOLO-LAPTOP-3 (Windows, PowerShell 5.1): install into a test folder, `firn version`, publish a newer nightly, `firn update` (0.1.5275 -> 0.1.5276, about 45 s), program built and run with `firn build` / `firn run`; user environment restored afterwards. Wine cannot run the Rust-built `firnc.exe` (missing `api-ms-win-core-synch` / `bcryptprimitives`), so only the real laptop covers this.

## Upgrade, atomic
manifest -> size + SHA-256 of the archive -> unpack into `versions/.stage-VER` -> selftest (compile + run hello with the staged firnc, FIRNLIB unset) -> rename to `versions/VER` + `.ready` -> `current` switched by symlink+rename -> selftest through `current`, on failure switch back. Any failure removes the stage; `current` is untouched.
Downgrade protection: every manifest has `min_version`; the client stores the highest as `floor` and refuses any release below it (`--force` overrides). Signature: per-platform `signature` field reserved (Ed25519, `lib/std/crypto` + appkit catalog scheme), empty today.

## Release channel (`tools/release/`)
- `publish.sh --channel stable|nightly [--version X.Y.Z] [--min-version] [--firnc BIN] [--firnc-for PLATFORM=BIN] [--gate-stamp F]`: version default `0.1.<git rev-list --count HEAD>`; lib from `git archive HEAD`; archive per platform (`.tar.gz`, Windows `.zip`), `manifest-<ver>.json` + `manifest.json` (written last, atomically). Refuses versions not newer than the channel.
- `stable` needs a gate stamp (`commit=<HEAD>`, `result=green`): test.sh stages against the known-red list + fixpoint. `nightly` does not.
- Output default `/root/firn-publish/channels/<channel>/` (served by `tools/release/channels/server.py`); `publish.sh` also copies `install.sh` and `install.ps1` to the channel root.
- `install.sh URL [channel]`: POSIX bootstrap (curl or file), checks SHA-256, then lets `firn` install itself and writes the shims.
- Platforms: linux-x86_64 and (with `--firnc-for windows-x86_64=firnc.exe`, built by `cargo build --release --target x86_64-pc-windows-gnu`) windows-x86_64; linux-aarch64 not yet.

## Merge check: formatting before main
`bash tools/fmt/premerge.sh [BASE]` runs `firnfmt -c` over every `.fi` file changed against `BASE` (default `origin/main`; committed, modified and untracked files; symlinks and `tests/lexneg/` are skipped). It lists the unformatted files and exits 1; `--fix` formats them. The formatter is built once per call with `$FIRNC`, `compiler/target/release/firnc` or `firnc` from `PATH` (`FIRNFMT=<bin>` skips the build).

`bash tools/fmt/install_hook.sh` installs a `pre-push` hook that runs it when the push updates `refs/heads/main` (`FIRN_SKIP_FMT=1` skips; a foreign hook is only replaced with `--force`; with a shared `core.hooksPath` it goes into that directory). Run `premerge.sh` before every merge to main, also without the hook.

Test: `bash tools/fmt/premerge_check.sh` (temporary git repo: unformatted new/modified/committed file is rejected and listed, formatted passes, `--fix`, skips, hook install and push blocking); `tools/fmt/run.sh` step 7 runs it.

## Tests
`bash tools/toolchain/prune_test.sh` covers `firn prune` (fake `FIRN_HOME` in a temp dir).

`bash tools/toolchain/run.sh` (temp dirs, trap cleanup): two+ fake versions, bootstrap over `file://` and `http://127.0.0.1`, shims, run/build, upgrade, list, project pins and ranges, stale-pin report, wrong hash, broken compiler (selftest), pin/unpin, use, floor/replayed manifest. With `WIN_FIRNC=<firnc.exe>` it also publishes a Windows archive and checks its content; it starts `tools/release/channels/server.py` and bootstraps through it (listing and path traversal give 404).

## Plan: Certus and OrientOS on `firn upgrade` (not switched yet)
Inventory 03.11.2026:
| project | compiler choice today | pin |
|---|---|---|
| Certus (`/root/certus-ui`, active repo) | 48 scripts `FIRNC=${FIRNC:-/root/firnc-gc/compiler/target/release/firnc}`, 2 hard-coded, `build-c073.sh` | none; fork binary |
| Certus (`/root/certus`, old split repo) | `vendor/firn/COMMIT` 52a13e75 + `hole-firn.sh`; scripts use `compiler/target/release/firnc` | stale |
| OrientOS (`osum`) | single point `vendor/firn/fetch-firnc.sh` builds `vendor/firn/bin/{firnc0,firnc1}` + `lib` from `vendor/firn/COMMIT` (b1e7f22c, 80 commits behind main 03.11.); check `tools/firnpin/check.sh [REF]` | commit |
| OrientOS Certus app | `tools/certus/ensure.sh`, `kernel/user/certus/build.sh`: `CERTUS_FIRNC` default fork | fork |

Fork `/root/firnc-gc` vs main: no source file only in the fork; Windows target, integrated assembler, `regalloc_a64`, inliner, ownership are on main
(docs/CERTUS-COMPILER-MERGE.md). Fork-only: GC runtime rounds after the freeze (card verifier `gccards.fi` + `--gc-cards`, perm realm
`gc_perm_seal`/`gc_perm_diag` (Certus `lib/js/gcperm.fi`, opt-in mode), `block_of` fast/slow split, 2 MiB chunk arena with `MADV_HUGEPAGE`, step hook, `gcpar.fi`), Windows seam
0024 (poll over 256 sockets, F_GETFL) and 0025 (thread CPU clock); German census names (`tools/certus/gc_api_rename.sh`).

Steps:
1. Port the fork-only GC rounds and seams to main (r68 rest), then the gate of docs/CERTUS-COMPILER-MERGE.md section 5.
2. Certus: `firn.toolchain` with `firn >=<first merged version>`; scripts take `FIRNC` > `firnc` from PATH (shim) > fork as explicit fallback.
3. OrientOS: bump `vendor/firn/COMMIT` after `tools/firnpin/check.sh origin/main` and its gates; then `fetch-firnc.sh` reuses an installed toolchain
   whose `COMMIT` equals the pin (firnc1 is still built from `bin/firnc1.fi` of that commit).
4. All consumers share one pin: `tools/pin/bump.sh VERSION` (docs/PIN-POLICY.md).
4. Server: installed in `/root/.firn` from `/root/firn-publish/channels` (nightly 0.1.4808 on 03.11.), PATH via `/etc/profile.d/firn.sh`; stable needs a
   green `tools/release/gate.sh` stamp. A run with `--stages` or `--no-fixpoint` writes `result=partial`, which does not open the channel.
