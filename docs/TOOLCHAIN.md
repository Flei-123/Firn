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
- Server release: `bash tools/release/publish.sh --channel nightly` from a clean checkout of main (builds `firnc` with `heavy`, version `0.1.<commit count>`, refuses a version that is not newer, writes `manifest.json` last). Without a publish nobody gets news: `firn update` only sees what was published.
- Windows: `firn update` works against `http(s)://` channels; the server channel is `file://`, so a Windows client needs the channel served over HTTPS (open, r-item) and a Windows archive (`--firnc-for windows-x86_64=BIN`).

## Upgrade, atomic
manifest -> size + SHA-256 of the archive -> unpack into `versions/.stage-VER` -> selftest (compile + run hello with the staged firnc, FIRNLIB unset) -> rename to `versions/VER` + `.ready` -> `current` switched by symlink+rename -> selftest through `current`, on failure switch back. Any failure removes the stage; `current` is untouched.
Downgrade protection: every manifest has `min_version`; the client stores the highest as `floor` and refuses any release below it (`--force` overrides). Signature: per-platform `signature` field reserved (Ed25519, `lib/std/crypto` + appkit catalog scheme), empty today.

## Release channel (`tools/release/`)
- `publish.sh --channel stable|nightly [--version X.Y.Z] [--min-version] [--firnc BIN] [--firnc-for PLATFORM=BIN] [--gate-stamp F]`: version default `0.1.<git rev-list --count HEAD>`; lib from `git archive HEAD`; archive per platform (`.tar.gz`, Windows `.zip`), `manifest-<ver>.json` + `manifest.json` (written last, atomically). Refuses versions not newer than the channel.
- `stable` needs a gate stamp (`commit=<HEAD>`, `result=green`): test.sh stages against the known-red list + fixpoint. `nightly` does not.
- Output default `/root/firn-publish/channels/<channel>/` (serving it over HTTPS is open).
- `install.sh URL [channel]`: POSIX bootstrap (curl or file), checks SHA-256, then lets `firn` install itself and writes the shims.
- Platforms: linux-x86_64 built here; linux-aarch64 / windows-x86_64 only via `--firnc-for` (no cross-built firnc0 yet).

## Merge check: formatting before main
`bash tools/fmt/premerge.sh [BASE]` runs `firnfmt -c` over every `.fi` file changed against `BASE` (default `origin/main`; committed, modified and untracked files; symlinks and `tests/lexneg/` are skipped). It lists the unformatted files and exits 1; `--fix` formats them. The formatter is built once per call with `$FIRNC`, `compiler/target/release/firnc` or `firnc` from `PATH` (`FIRNFMT=<bin>` skips the build).

`bash tools/fmt/install_hook.sh` installs a `pre-push` hook that runs it when the push updates `refs/heads/main` (`FIRN_SKIP_FMT=1` skips; a foreign hook is only replaced with `--force`; with a shared `core.hooksPath` it goes into that directory). Run `premerge.sh` before every merge to main, also without the hook.

Test: `bash tools/fmt/premerge_check.sh` (temporary git repo: unformatted new/modified/committed file is rejected and listed, formatted passes, `--fix`, skips, hook install and push blocking); `tools/fmt/run.sh` step 7 runs it.

## Tests
`bash tools/toolchain/prune_test.sh` covers `firn prune` (fake `FIRN_HOME` in a temp dir).

`bash tools/toolchain/run.sh` (temp dirs, trap cleanup): two+ fake versions, bootstrap over `file://` and `http://127.0.0.1`, shims, run/build, upgrade, list, project pins and ranges, stale-pin report, wrong hash, broken compiler (selftest), pin/unpin, use, floor/replayed manifest. Windows under Wine: not yet (no Windows firnc archive, `fs` has no Windows twin).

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
   green `tools/release/gate.sh` stamp.
