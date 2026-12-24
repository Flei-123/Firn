# Packages: manifest, dependencies, pins, lock

One flow for Firn projects, built from three parts. The manifest format and the compiler side already existed (`docs/ROUND48.md`, `docs/ROUND93.md`); the `firn` driver (`lib/toolchain/pkg/`) adds fetching and pinning of git dependencies on top. Registry: a package index of static files (below), no hosting. `tools/firn/firn` is the same driver run from a source tree.

| file | written by | says |
|---|---|---|
| `firn.package` | you / `firn new`, `firn add`, `firn remove` | name, version, `source`, `start`, `public`, `needs NAME PATH [VERSION]` (parsed by both compilers, unchanged) |
| `firn.deps` | `firn add`, `firn fetch`, `firn deps update` | one row per git dependency: `NAME URL REF COMMIT TREE-SHA256` |
| `firn.lock` | `firn build` (`firnc --package --lock`) | SHA-256 over every source file of every package that went into the build, one `package` line each, `total` over all |
| `.firn/deps/NAME` | `firn fetch` | the checkout of a git dependency (not committed, `.gitignore` has `/.firn/`) |

There is no `firn.toml`: `docs/ROUND48.md` section 1 explains why the manifest is a line format that both compilers parse.

`firn.lock` belongs to the compiler (format fixed by round 93), so the pins of git dependencies live in `firn.deps`. Together they cover the sources: `firn.deps` pins what is fetched, `firn.lock` pins what is compiled.

## Flow

```
firn new cli app                     # template (firn new --list): cli, lib, web-api, desktop-app, game
firn new app --console               # program: firn.package, src/main.fi, tests/
firn new gui --app                   # fUi app: firn.package, fui.app, main.fi, data/ (firn build --target web|android|windows|linux)
firn new geo --lib                   # library: no start, importable via needs
cd app
firn add geo ../geo                  # path dependency   -> needs geo ../geo 0.1.0
firn add txt https://host/txt.git v1 # git dependency    -> pinned commit + tree hash in firn.deps
firn build .  -o app                 # fetches what is missing, builds with --package, writes firn.lock
firn build . -o app --locked         # refuses to build when firn.lock does not match the sources
firn test                            # fetches, then runs tests/*.fi (TAP)
firn tree                            # dependency graph, transitive
firn deps update txt                 # re-resolve REF (branch/tag), re-pin
firn remove txt                      # needs line, firn.deps row and checkout
firn verify                          # re-hash all checkouts against firn.deps
```

Sources of a dependency: a directory with a `firn.package` (path) or a git URL (`https://`, `ssh`, `file://`, `git@`, `*.git`). `REF` is a branch, tag or commit; empty means the default branch.

## Pins and hashes

- `firn add` / `firn deps update` resolve `REF` to a full commit and write `NAME URL REF COMMIT TREE-SHA256`. `REF` is only used again by `firn deps update`. (`firn update` updates the toolchain, not the project.)
- The tree hash is the SHA-256 of the sorted list `sha256(file)  ./path` over all files and symlinks of the checkout, without `.git/` and `.firn/`.
- `firn fetch`: a checkout whose hash matches is kept (`have`). Otherwise it is rebuilt from the cache at the pinned commit and compared. A wrong hash is an error (`checksum mismatch for NAME`, exit 125). A row without commit/hash gets pinned, unless `--locked` is given (then it is an error).
- Nothing is ever resolved from `REF` during `build`/`test`/`fetch` once a row is pinned, so the same `firn.deps` gives the same sources on every machine.

## Offline

Every git fetch goes through a bare mirror in `$FIRN_PKG_CACHE` (default `~/.cache/firn-pkg/git/<hash-of-url>.git`). After the first fetch `FIRN_OFFLINE=1` (or `firn fetch --offline`) works from the cache and from existing checkouts; an uncached dependency fails with `cannot fetch ... (offline, not in cache)`. A clean checkout of the project with `firn.deps` committed rebuilds without network when the cache is warm.

## Transitive dependencies

A dependency with its own `firn.deps` fetches its git dependencies into its own `.firn/deps` (nested; its `needs` lines point there). `firn fetch` walks the whole graph (path and git packages, every package once).

## Module names

A module name has to be unique inside its package only. Two packages (or a package and the project) may both have a private module `util`: each file imports the one next to it, and `import PKG.util` names the public module of another package. Two files of one name inside the same package are `name conflict: module 'util' comes from two files`. One file cannot import two modules that end in the same name.

## Diamond dependencies: one version per package

Two dependents may need the same package (`app -> a -> txt`, `app -> b -> txt`). A build contains ONE `txt`. The rules, the same in `firnc0` and `firnc1`:

1. Different versions: the highest wins (`docs/ROUND93.md`). A `needs NAME PATH VERSION` line is a wish: the winner has to be at least that version with the same first number, otherwise `dependency 'txt' is version 1.0.0, needed is 0.1.0 or higher with the same first number` (at the line of the `needs`).
2. Same version, same content: one package. `firn fetch` writes the tree hash of every git checkout to `<checkout>/.firn/pin` (not part of the tree hash). Two directories with the same name, the same version and the same non-empty pin are the same package; the smaller root path wins, whatever the order the edges were found in, so `firn.lock` is deterministic and lists the package once.
3. Same version, different content (different pin, a pin on one side only, or two path directories): `package 'txt' comes from two directories with version 0.1.0`.

`firn fetch` checks the same rules before the compiler runs (`conflict: dependency 'txt' 0.1.0 resolves to ... and to ...`: same version from two different git sources, or `is checked out twice`: two path directories). Different versions from different sources pass and are left to rule 1. `firn verify` also checks the pin marker (`pin marker missing or stale: run firn fetch`).

`firn tree` marks the outcome of these rules for every package that occurs in more than one directory: `[used]` (the copy the compiler uses), `[not used: 0.2.0 wins]` (a lower version), `[not used: same package as the used copy]` (same version and pin, larger root path) and `[conflict: same version, different content]` (rule 3; no copy is used). A package that occurs once has no mark.

Each dependent still keeps its own nested checkout in `.firn/deps` (cheap, from the cache); only one of them is compiled. The compiler trusts the pin file: it is as good as the last `firn fetch`/`firn verify`.

## Example

`examples/pkg_demo`: `app` needs `greet` by path.

```
cd examples/pkg_demo/app && firn build . -o /tmp/app && /tmp/app    # hello, world!
firn test                                                          # passed 1, failed 0
```

## Checks

`bash tools/firn/add_check.sh` (pins, transitive deps, diamonds, hash mismatch, offline, update, remove, conflict, example) and `bash tools/firn/test_firn.sh` (driver, 21 checks).

## Not there yet

Vendoring, patch overrides, signed releases, publishing to a remote index, a default public index. See the ecosystem items in the roadmap.

## Package index and SemVer requirements

The index is a directory of static files, usually a git repository: `packages/NAME`, one line per release.

```
VERSION GITURL COMMIT TREE-SHA256 [yanked]
```

It only points at git commits; nothing is hosted. `FIRN_REGISTRY` names it: a local directory (or `file://` to one), or a git URL, which is cloned into the cache. There is no built-in default index yet.

```
export FIRN_REGISTRY=https://host/firn-index.git     # or a local checkout
firn search TEXT                  # names containing TEXT, newest version, release count
firn add geo@^1.2                 # highest release not yanked that matches
firn add geo                      # same as geo@*
firn publish [DIR]                # writes packages/NAME in a local index checkout; commit and push it yourself
firn yank geo 2.0.0               # resolution skips it; existing pins keep working
firn deps update geo              # resolves the stored requirement again (firn.deps keeps `@^1.2` in the REF column)
```

`firn publish` checks before it writes:

- `firn.package` has a valid `package` name, a `MAJOR.MINOR.PATCH` version and an `edition` line, and no `needs` line leaves the package.
- The working tree is clean and `HEAD` is already in the `origin` URL (`FIRN_PUBLISH_URL` overrides it). The checksum is computed from a fresh checkout of that commit, so it is the one consumers compute.
- The version is not published yet, and the name does not belong to another URL.

Requirements follow Cargo: `1.2.3` and `^1.2.3` (caret; `^0.2.3` = `<0.3.0`, `^0.0.3` = `<0.0.4`), `~1.2` (`<1.3.0`), `=1.2.3`, `>=1.2, <2` (comma or space), `1.*`, `*`. A pre-release is only chosen when the requirement names a pre-release of the same `x.y.z`. Precedence follows semver.org (`lib/toolchain/pkg/semver.fi`, `tests/7720_pkg_semver.fi`).

The compiler still resolves diamonds as described above (highest wins, same first number). The index picks the version once, at `firn add` / `firn deps update`; the result is an ordinary pinned git dependency in `firn.deps`, and `firn.lock` stays as it is. Three example packages: `examples/pkg_registry/`.

## What a package cannot do while it is installed

Nothing of a package is executed: there are no build scripts. Everything that comes from an index or from the `firn.deps` of a dependency is checked before it reaches a path or `git` (`lib/toolchain/pkg/pkgname.fi`, `tests/7721_pkg_names.fi`):

- Names are identifiers (letters, digits, `_`, at most 64, no Windows device name), so a name cannot leave `.firn/deps`.
- URLs are `https`, `http`, `ssh`, `git`, `file`, `git@host:path` or a path ending in `.git`; no `ext::`/`fd::` transports, nothing that starts with `-`; `git` runs with `GIT_ALLOW_PROTOCOL` set accordingly.
- Symlinks are written as plain files (`core.symlinks=false`), a committed `.firn/` is removed, and a downloaded package whose `needs` points outside of itself is refused.
- The SHA-256 of the checkout must match `firn.deps` (and the index), else the checkout is deleted.

Tests: `bash tools/firn/test_registry.sh` (index, versions, yank, checksums, hostile input), run by `tools/packages/run.sh`.

## Templates, check, doc

`firn new TEMPLATE NAME` copies `tools/firn/templates/TEMPLATE` (`__NAME__` is replaced by NAME): `cli` (std.args), `lib`, `web-api` (webfw), `game` (headless state/step/render loop), `desktop-app` (fUi via `fui new`). Each has `firn.package`, `src/`, `tests/` and a README; `bash tools/firn/test_templates.sh` creates every template and runs `firn build`, `firn test`, `firn fmt -c` and the program.

`firn check [x.fi...|DIR]` type-checks only. `firn doc [DIR|x.fi|std.mod]` writes the API as Markdown (`--html` one searchable page, `--search TEXT`, `-o FILE`); it reuses the header and export scan of `tools/gen_libs_index.py`. `firn add std.json` says that bundled libs need no `add`.

The book with tested examples is `docs/BOOK/` (`bash tools/book/run.sh`). Diagnostic helps (`= help:` lines) in firnc0 and firnc1: `bash tools/diag/run.sh`.
