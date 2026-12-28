# fui.page

Page files: what stands where in a window, checked at build time and interpreted at run time. The look and the layout stay in the
stylesheet. The format is documented in `docs/fui-style.md` ("A page like HTML").

## Entry points

- `pageapp` — a `fui.app` program: `show`, `on`, `watch`.
- `pageview` — any host: `create`, `add_source`, `add_asset`, `load`, `build`, `click`, `change`. No `fui.app`.
- `pagehost` — what a host implements: `put(ud, elem) -> node` and `close(ud)`. `pagebare` is that host on a bare scene.
- `pagemsg` — message keys (`~key`) out of an `.opmsg` catalog; a host with its own catalog calls `pageview.set_translator`.
- `pagegen` — writes the typed `<name>_page.fi` module, run by `tools/fui/pagec` (by `tools/fui/pages.sh` and `fui build` for a
  whole folder).

## Files

| step | files |
|---|---|
| read | `pagecursor`, `pagedecl` (top level), `pageelem` (lines), `pageexpr` |
| tables | `pagemodel`, `pageerr` |
| check | `pagecheck`, `pagerules`, `pageenv`, `pagetypes` |
| run | `pagestate`, `pagevalue`, `pageeval`, `pagerun`, `pagecontrol`, `pageprops` (`name=value` on an element), `pagekeys` (identity across rebuilds) |
| host side | `pageview`, `pageapp`, `pagewidgets` (standard controls, imported only by pages that have one), `pageimages`, `pagebare`, `pagefiles` (live reload; `lib/@web` has a stub), `pagereport`, `pagemsg`, `pageuistr` |

## Rules

- A name that does not resolve is a finding with file, line and column; nothing is silently empty.
- A file that does not load leaves the page as it was.
- A new element word goes into `pageelem.is_element_word`, `pagerules`, `pagecontrol` and both hosts (`pageapp`, `pagebare`).

## Tests

`tools/fui/page_main.fi` (format, clicks, keyboard, reload, bare host), `tools/fui/pagefield_main.fi` (text fields, pictures), `tools/fui/pagecarry_main.fi` (state across rebuilds), `tools/fui/pageprops_main.fi` (`scroll`, `segments`, `progress`, properties), `tools/fui/pagetoolkit_main.fi` (picture button, `messages toolkit`, role alpha), `tools/fui/pages.sh --check examples` (generated modules
are current), `tools/fui/check_explorer_size.sh` (the explorer does not grow). All run from `tools/fui/run.sh`.
