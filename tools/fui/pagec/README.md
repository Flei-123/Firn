# pagec

The page compiler: `pagec [--check] <file.page>` checks a page file (`lib/fui/page`) and writes `<name>_page.fi` next to it.
Exit code: 0 good, 1 findings or a stale module, 2 usage or a file that cannot be read or written. Called by
`tools/fui/pages.sh` for a whole folder (`fui build`, the gate in `tools/fui/run.sh`).
