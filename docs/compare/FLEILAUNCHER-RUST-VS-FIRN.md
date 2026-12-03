# FleiLauncher front end: Rust/Tauri vs Firn/fUi (03.12.2026)

Task (Justin): the FleiLauncher layout without a back end, once as Rust (the real Tauri 2 + Svelte 5 launcher with a mocked back end) and once in Firn (fUi); compare design, code, effort and speed on HOLO-LAPTOP-3.

## What was built
| | Rust/Tauri | Firn/fUi |
|---|---|---|
| Code | the unchanged Svelte 5 front end of `/root/FleiLauncher`; `invoke`, events, dialog/opener/shell plugins and the social `fetch` replaced through Vite aliases by `src/mock/*` (static data) | `examples/fleilauncher_ui` (13 files), widgets `lib/fui/kitpill.fi`, avatar picture in `kitapp.account_draw` |
| Back end | one 9-line Tauri 2 crate (`tauri` only), same release profile as the original (LTO, opt-level s, strip) | none |
| Screens | everything the original has (6 screens, profile detail/editor, mod detail, account menu, dialogs, singleplayer) against mock data | **6 main screens**: Home, Mods (search button, 3 pills, 40 hit rows), Server sync, Friends, Mod Creator, Settings (10 cards, scrolls). Not rebuilt: profile detail/editor, mod detail, account menu, dialogs, singleplayer. Live: navigation, hover/lift/glow, text fields, language choice, Mods search + pills |
| Data | `src/mock/data/launcher.json` | `data/launcher.json` (same file, same generator `tools/compare/fleilauncher/gen_mock_data.py`) |
| Window | frameless (`decorations:false`), own title bar from the Svelte code | native title bar **plus** the drawn bar: no fUi runner enables `window.frame_own` (roadmap r1737) |

## Method
- Machine: HOLO-LAPTOP-3, Windows 11 Home, i7-1185G7, 15.8 GB RAM, display scale 125 %, WebView2 158.0.4370.45. Both apps started by `Start-Process` from `tools/compare/fleilauncher/measure.ps1`, 5 runs each, medians (min-max in the CSV rows quoted below), warm file cache, nothing else started by the test.
- Window visible = first visible top-level window of the process. Content drawn = at least 150 sampled accent-green pixels in a screen grab of the window (the green "+ New profile" button, the logo, the nav bar), polled every ~10 ms; the grab itself costs a few ms.
- Memory: sum over the whole process tree (app + all `msedgewebview2` children) of Working Set (counts shared pages once per process, so it overstates) and Private Bytes, 15 s after the content is visible (idle) and after clicking through all six screens incl. the Mods search (nav). CPU idle: CPU seconds of the tree between t=5 s and t=15 s after the content appears, in percent of one core.
- Not measured: **frame time while scrolling** (the fUi screen runner has no frame hook yet, roadmap r1740; the browser rAF run was not done), cold start after a reboot, other DPI.
- The measured Firn exe was built before the unused frame-log code was removed from the example; the difference is dead code that never ran.
- Tauri was built on the laptop (MSVC, `cargo build --release --features custom-protocol`), Firn on the shared server (`firnc --target=x86_64-windows --opt-level=release-fast`); the machines differ, so build times are indicative.

## Results (median of 5 runs)
| Metric | Rust/Tauri | Firn/fUi | Factor (Tauri / Firn) | Remark |
|---|---|---|---|---|
| Window visible | 94 ms (93-107) | 1314 ms (1281-1641) | 0.07 | WebView2 shows its empty window at once; Firn opens the window late |
| Content drawn | 1018 ms (984-1085) | 1730 ms (1352-2159) | 0.59 | Firn is 1.7x slower to the first full frame |
| Working Set idle | 380.7 MB | 171.6 MB | 2.2 | 7 processes vs 2 |
| Private Bytes idle | 163.7 MB | 160.3 MB | 1.02 | Private bytes are almost equal |
| Working Set after navigation | 506.3 MB | 175.7 MB | 2.9 | Tauri grows by 125 MB, Firn by 4 MB |
| Private Bytes after navigation | 264.9 MB | 158.7 MB | 1.7 | |
| CPU idle (10 s) | 2.27 % (0.6-2.9) | 0.61 % (0.15-9.7) | 3.7 | Firn run 1 had a 9.7 % outlier, the other four 0.15-0.61 % |
| Processes | 7 | 2 | 3.5 | second Firn process not investigated |
| Exe size | 3,997,696 B | 3,994,423 B | 1.00 | Tauri needs the system WebView2 runtime besides; Firn needs `data/` (248,008 B) |
| Frame time scrolling | not measured | not measured | - | see Method |
| Build clean | 896.6 s (laptop, incl. 406 crates download) | 21.7 s / 28.9 s (server) | 31-41 | + `vite build` 3.3 s |
| Build incremental | 404.2 s, 370.1 s (laptop, LTO link dominates) | same as clean (no incremental cache in firnc0) | 13-19 | |
| Lines, equivalent scope (shell + 6 screens) | 2,473 (11 Svelte/CSS files) | 877 + 82 lib (14 files) | 2.6 | not equal scope: the Svelte views contain the real behaviour |
| Lines, whole front end | 6,338 (32 files) + 141 mock + 9 Rust | 877 + 82 | - | the original back end is 10,465 Rust lines (mocked away) |
| Dependencies | 114 npm packages (13 direct), 406 crates (2 direct), WebView2 | 0 external; 156 in-tree fUi/std modules (87,157 lines) compiled in | - | |

Raw rows: `Label,Run,WinMs,ContentMs,WsIdleMb,PrivIdleMb,Procs,CpuIdlePct,WsNavMb,PrivNavMb` on the laptop in `C:\Users\justi\FirnCompare\results\*.csv`.

## Design (honest)
Screenshots (server renders, same 1180x760 window; the original in headless Chromium with the DejaVu fallback font, the Firn app in the fUi headless renderer): `docs/compare/fleilauncher/{tauri,firn}-{home,mods-results,sync,friends,creator,settings,settings-bottom}.png`. Live window grabs from the laptop are in `C:\Users\justi\FirnCompare\results\shots\`.
- Same: colours, spacing, side bar rhythm (46 px), cards, hover lift + glow, accent glow behind the primary buttons, grid ground, Lucide icons, logo (WebP), launcher palette.
- Differs: (1) **font**: the original uses `Inter, system-ui` (Segoe UI on Windows), Firn its own UI font, so pills/buttons are 5-15 % narrower and the lines break differently; (2) text rendering is grayscale without hinting in fUi, ClearType in WebView2; (3) nav badge is green in Firn, red in the original; (4) no emoji glyphs (flags, bug, bulb, zap) and no zap icon on "Perf pack"; (5) selects are closed boxes only, the text area shows its text centred; (6) the slider does not drag; most buttons are inert; (7) double title bar on Windows (r1737); (8) the footer text says "Firn . fUi" instead of "Tauri 2 . Svelte 5 . Rust".
- Shadows and blur: the original uses no backdrop blur; box-shadow glows are matched by `kit.glow_rect`.

## Effort (tool steps of this session, about 46 min wall clock in total)
- Tauri variant: about 25 steps. Most of it was not the mock (3 files + alias) but the pipeline: copying the project to the laptop (binary transfer quirk, below), a 15 min clean build, a second 6 min build because the Tauri identifier would have shared the WebView2 profile of the real launcher.
- Firn variant: about 55 steps: 25 reading kits (`kitapp`, `kitfx`, `kitform`, `kit`), 20 writing the 13 files, 10 headless screenshots and fixes. It compiled on the first try, the first full Home render was already close.
- fUi parts that were missing and were added: pill tabs, choice buttons, status dot, section caption with count, tag chip, solid button, badge (`kitpill.fi`), avatar picture in the account box. Still missing (roadmap r1737-r1740): own window frame in the runner, red badge colour, text area, checkbox row, wrapped paragraph with bold lead, dropdown popup, emoji glyphs, avatar from URL, generic frame log.

## Traps found
- `remote_write source=` writes the text `b64:<base64>` on the laptop devices (not raw bytes): decode with `C:\Users\justi\FirnCompare\unb64.ps1`, send files in parts of at most 900 KB.
- The Tauri identifier `com.fleitec.fleilauncher` shares the WebView2 profile with the installed launcher: the mock uses `com.fleitec.fleilauncher.mockcompare`. Its profile folder `%LOCALAPPDATA%\com.fleitec.fleilauncher.mockcompare` can be deleted.
- Avatars come from `mc-heads.net` in the original; the mock rewrites them to a local `steve.png`.

## Reproduce
```
python3 tools/compare/fleilauncher/gen_mock_data.py out.json
python3 tools/compare/fleilauncher/metrics.py <firn> <tauri-mock> /root/FleiLauncher out.json
FIRNLIB=lib firnc --target=x86_64-windows --opt-level=release-fast -o FleiLauncherFirn.exe examples/fleilauncher_ui/src/main.fi
powershell -File tools/compare/fleilauncher/measure.ps1 -Exe <exe> -Label <name> -Runs 5   # on the laptop
```
Not a third variant: a pure Rust native UI (egui/iced/slint) would be the fair "Rust without a browser" comparison; not built.
