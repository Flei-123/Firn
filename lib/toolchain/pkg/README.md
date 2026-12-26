# lib/toolchain/pkg

Git dependencies and the package index of the `firn` driver (docs/PACKAGES.md). Entry: `pkgcmd.fi`
(`dispatch` for the commands, `ensure` before a build).

| file | task |
|---|---|
| `pkgcmd.fi` | `add`, `remove`, `deps`, `fetch`, `search`, and the command table |
| `pkgpublish.fi` | `publish`, `yank` |
| `pkgindex.fi` | read the index (`packages/NAME`), resolve a requirement |
| `semver.fi` | versions and requirements |
| `pkgfetch.fi` / `pkgtree.fi` | walk the dependency graph: `fetch`, `verify` / `tree` |
| `pkgpin.fi` | install one dependency and pin it |
| `pkgstore.fi` / `pkghash.fi` | git mirror cache and checkout / tree checksum |
| `pkgdeps.fi` / `pkgmanifest.fi` | `firn.deps` / the lines of `firn.package` |
| `pkgname.fi` | what names, URLs, refs and hashes are accepted (the security boundary) |
| `pkgsys.fi` | messages, cache location, running git |

Tests: `tests/7720_pkg_semver.fi`, `tests/7721_pkg_names.fi`, `tools/firn/add_check.sh`,
`tools/firn/test_registry.sh`; gate `tools/packages/run.sh`.
