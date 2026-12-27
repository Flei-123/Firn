# fUi

fUi is the user interface toolkit of Firn. One source builds a native window, a web page (WebAssembly), an Android app and a Windows program.
Apps are written against `fui.app` and built with the `fui` command (`tools/fui/cli/fui`).

**Start here: [quickstart, from an empty folder to a running app](../fui-quickstart.md).**

`fui` is the entry for app authors. `firn new NAME --app` and `firn build --target ...` call the same tool.
The released Firn toolchain (`install.sh`) does not contain `fui` yet, so use a clone of the repository.

## I want to ... -> read ...

| I want to | Read |
|---|---|
| create, run and rebuild an app | [quickstart](../fui-quickstart.md), [fui-build.md](../fui-build.md) |
| find a control | [controls.md](controls.md) |
| copy a complete program | [cookbook.md](cookbook.md) |
| look up a signature | [api.md](api.md) |
| search the whole library | `firn doc lib/fui --html -o fui.html` (needs python3), `docs/LIBS.md` (generated: `bash tools/gen_libs_index.sh`) |
| use flexbox-like layout | [fui-lay.md](../fui-lay.md) |
| build a phone screen | [fui-mobile.md](../fui-mobile.md), [fui-screen-platforms.md](../fui-screen-platforms.md) |
| add navigation | [fui-nav.md](../fui-nav.md) |
| style an app | [fui-design-system.md](../fui-design-system.md), [fui-style.md](../fui-style.md), [fui-webtheme.md](../fui-webtheme.md) |
| make or change a theme | `examples/fui_apps/theme_editor/`, [theme format](../../lib/fui/themeio/FORMAT.md) |
| write a full-screen app with its own look | [fui-kit.md](../fui-kit.md) |
| use files, clipboard, dialogs of the system | [fui-services.md](../fui-services.md) |
| embed a web view or a terminal | [fui-webview.md](../fui-webview.md), [fui-terminal.md](../fui-terminal.md) |
| see the large example apps | `examples/fui_apps/`, [fui-editor.md](../fui-editor.md) |
| understand painting and the GPU path | [fui-painter-backend.md](../fui-painter-backend.md), [fui-gpu-path.md](../fui-gpu-path.md), [fui-list-rows.md](../fui-list-rows.md) |
| check quality (lint, audit, reload) | [fui-quality.md](../fui-quality.md) |
| check what was never tried on real hardware | [fui-real-devices.md](../fui-real-devices.md) |

## Layers

From the top; an app normally needs only the first two.

| Layer | What it is | Where |
|---|---|---|
| App API | window, labels, buttons, fields, containers, lists | `lib/fui/app.fi` |
| Controls | everything else: toggles, menus, dialogs, tables, trees | `lib/fui/appctl.fi` |
| Kit and screen | full-screen apps with their own look (`screen.run`) | `lib/fui/kit*.fi`, `lib/fui/screen.fi` |
| Design system | tokens and page templates | `lib/fui/ds_*.fi` |
| Painter | pixels: shapes, text, pictures | `lib/fui/painter.fi` |

Platform code sits in `lib/@linux`, `lib/@web`, `lib/@android` and `lib/@windows`; the compiler picks the folder, the app has no `#if`.

## Platforms

| Platform | State |
|---|---|
| Linux (X11) | tested: automated gates on a virtual X server, `--shot` goldens |
| Web (wasm) | tested: headless Chromium, pixel comparison with the native picture |
| Windows x64 | cross built; the gates run it under Wine only |
| Android | cross built; smoke test on an emulator. Open checks for real phones: [fui-real-devices.md](../fui-real-devices.md) |
| OrientOS | no native backend; the `.wasm` of an app runs in its wasm host (`tools/wasm/abicheck.sh`) |
| macOS, iOS | not supported |

`fui run` and `fui dev` start native and web. Android and Windows are built with `fui build --targets android|windows`; `fui verify --targets android` installs and starts the APK on an emulator.

## Older analyses

[fui-gap-analysis.md](../fui-gap-analysis.md), [GAP-ANALYSE-0710.md](../GAP-ANALYSE-0710.md) and [fui-mobile-gap.md](../fui-mobile-gap.md) are dated snapshots, not the current state. Open work is tracked outside the repository.

## Keeping these pages true

`bash tools/fui/docs_gate.sh` checks links, the generated pages (`controls.md`, `api.md`) and compiles every cookbook program.
