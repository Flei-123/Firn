# lib/@web/fui/page

Browser variants of `lib/fui/page` modules; the `wasm32-browser` target picks them over the originals.

- `pagefiles.fi` — stub of the page file watcher (a browser page has no files). Caller: `lib/fui/page/pageapp`.
- Gate: `tools/fui/run.sh` builds `examples/fui_controls` for the browser.
