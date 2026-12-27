# fUi style layer: building blocks first, a CSS-subset sheet on top

Question (Justin, 03.12.2026): how do we get a cool design easily, with many building blocks as in fUi, or with some kind of CSS?

**Decision: both, in this order.** Building blocks stay the base (`ds_*` tokens, kit widgets, `lay`/`flex` layout). On top sits a small declarative style sheet, `fui.fss` (`app.fss`), that maps a CSS subset onto the style system that already exists (`style.Style`, `sheet.Sheet`). Hot reload of that file is where the design speed comes from.

## What was already there, and what is new

| Piece | State |
|---|---|
| `lib/fui/style.fi` | one `Style` value for every widget: colours, gradient, box shadow, glow, border, radius, padding, font, spacing |
| `lib/fui/sheet.fi` | selector to `Style` rules with specificity, inheritance of five values, transition and transform values; **no text reader** (its header says a CSS reader must reuse `lib/css`) |
| `lib/fui/anim.fi`, `scene.fi` | tween of `transition` values on state changes, restyle with a fingerprint memo over the sheet |
| `lib/fui/hotreload.fi` | file watcher that waits until a write has settled |
| **new** `lib/fui/fss/` (14 files, 2663 lines) | the text reader, the live reload range and the `fui.app` glue |
| **new** `lib/fui/widgetcursor.fi` | interaction defaults of the retained widgets (cursor zone, hover and press layer) |
| **new** `lib/fui/appcheck.fi`, `appsweep.fi` | layout invariants and the 400..2000 x 300..1200 resize sweep |

## Format

```css
:root { --accent: #7c5cff; --radius: 12px; }
#sidebar .nav:hover { background: #23263a; color: text; }
button.primary { background: var(--accent); border-radius: 8px; transition: 120ms ease-out; }
.card { background: linear-gradient(135deg, #23263a, #1b1d29); box-shadow: 0 4px 16px #00000066; }
.card:hover { glow: var(--accent) 50% 0% 90% 70% 22%; }
```

- **Selectors**: widget kind (`button`, `label`, `card`, `toggle`, `box`, `text`, ...), `.class` (up to 4 per rule), `#id`, `*`, states `:hover :active :focus :disabled :selected`, one descendant part (`#a .b`, `.a .b`, `card button`), comma groups. Not supported (error, never ignored): `>`, `+`, `~`, attribute selectors, chains of three, `@` rules.
- **Cascade**: the order of `sheet.fi`: id 10000, class and state 100, kind 1, ancestors count along, later rule wins a tie.
- **Variables**: `--name: value;` (global, defined top to bottom) and `var(--name, fallback)`, expanded at load time.
- **Values**: lengths in px (design points), `#rgb #rgba #rrggbb #rrggbbaa`, `rgb()`, `rgba()` (also `rgba(surface, 0.8)`: a name or theme role with its own alpha), `transparent`, a few names, **theme roles** (`accent`, `surface`, `text`, `muted`, ... so a theme switch still restyles), `linear-gradient(<angle>|to <side>, c0, c1)` (two stops), times in `ms`/`s`, angles in `deg`.
- **Properties**: `background`, `color`, `border` / `border-color` / `border-width`, `border-radius`, `padding` / `padding-x` / `padding-y`, `opacity`, `box-shadow` (x is ignored: shadows are vertical), `glow` (extension: `<colour> [x% y% rx% ry% k%]`), `font-size`, `font-weight`, `font-style`, `font-family` (aliases registered with `fss_load.font_family`), `letter-spacing`, `line-height`, `text-align`, `text-shadow`, `width`, `height`, `transition` (`<time> [linear|ease|ease-in|ease-out|ease-in-out|spring]`), `transform` (`translate`, `scale`, `rotate`).
- **Layout**: `display: flex | grid | block`, `flex-direction`, `flex-wrap`, `justify-content`, `align-items`, `align-self`, `gap` / `row-gap` / `column-gap`, `flex` / `flex-grow` / `flex-shrink`, `grid-template-columns` (px, `fr`, `auto`, `repeat(n, ..)`, up to 8), `grid-area: <row> / <column>`, `margin` and `padding` (1 to 4 values and per side), `min-width` / `max-width` / `min-height` / `max-height`, `overflow: visible | hidden`. The sheet wins over the program where it names a value; when the rule goes, the program's value is back (`tools/fui/sheetlayout_main.fi`).
- **Glass**: `backdrop-filter`, see below.
- **Not there yet**: `@keyframes` (use `fui.keyframes`), `!important`, `box-shadow: inset`, `position`, `calc()`.
- **Errors**: `line:col: message 'name'` (`fss_report`), the broken rule is skipped, the rest loads. 

## Glass: one line on any box

```css
.card { backdrop-filter: blur(24px) saturate(1.6); background: rgba(20, 32, 56, 0.6); border: 1px solid rgba(205, 228, 255, 0.24); border-radius: 18px; }
```

The same from code: `lay.glass(a, node, 24, theme_or_hex_tint, 153)` (blur in px, tint, its alpha 0..255). `backdrop-filter: acrylic | mica | liquid` takes the look of the theme instead of numbers and follows the theme's `glass` level.

- `background` is the tint. Give it an alpha, an opaque one hides the glass. Gradients work.
- **Without transparency** (the system asks for less of it) the box shows its tint opaque. Nothing to do in the app.
- **On a GPU canvas** the pane is made on the CPU and costs a read-back: the same pixels, slower.
- **One way**: menu, dialog, title bar, tooltip and your box all draw through `lib/fui/glasspane.fi`. There are no fixed places; a pane is found again by where it is and how it looks. `tools/fui/check_glass.sh` is red when a second way appears.
- **Cost**: an unchanged backdrop is not blurred again. After a change only the changed area plus the reach of the blur is. A partial repaint gives the same pixels as a whole one (`tools/fui/boxglass_main.fi`).
- **Limits**: a box inside a turned or scaled group, or in a group with `opacity`, blurs what lies at its untransformed place. One radius for all corners when the tint is a gradient, one colour for all sides of a border.

## A page like HTML

What stands where is a page file (`.page`), the look and the layout are the stylesheet. Indentation nests, as `<div>` does:

```
// app.page
state tab = "files"
list places(sign, name) = [desktop "Desktop", download "Downloads"]
on open

part tile(sign, name)
  button.tile @open(name)
    svg.big folder(sign)
    "{name}"

.page
  button.tab.on?(tab == "files") "Files" @set(tab, "files")
  if tab == "files"
    each p in places
      tile p.sign p.name
```

```
tools/fui/pagec/pagec app.page          # checks the file and writes app_page.fi next to it
```

```
pageapp.show(a, app_page.new_view())
pageapp.on(a, app_page.ON_OPEN, open)   // fn open(a: *mut app.App); pageapp.value(a) is the name
pageapp.watch(a, "app.page")            // saving the file changes the window
```

| line | means |
|---|---|
| `.a.b` | a box with classes; `.a.{name}` takes a class from a value, `.on?(flag)` adds it when true |
| `"Text {value}"`, `~key` | a text; a message key of the catalog named by `messages "file.opmsg"`; `messages toolkit` takes fUi's own catalog (`fui.uistr`) in the current language |
| `button`, `text`, `svg`, `photo`, `meter` | elements; their value follows the classes: `svg.sign ICON`, `photo asset("a.jpg")`, `meter 60` |
| `entry`, `password` | a one-line text field on a text state: `entry name "hint"`; typing writes the state (and fires `@name`) |
| `image` | pixels the program draws: `image "name"` shows what `pageapp.image(a, "name", img, w, h)` registered |
| `scroll` | a column that scrolls on its own, with the lines below it as content (at most 8 per page) |
| `progress` | a progress bar: `progress percent "name"` |
| `segments` | a segmented switch on a text state: `segments state "name" "a" "b"` |
| `name=value` | properties behind the values and before `@`: `disabled=cond`, `tooltip="text"`, `label="accessible name"`, `unit="px"` (slider, progress), `full=true` (as wide as its line), `wrap=true` (a text that breaks into lines; `wrap="center"` keeps it centred), `min_height=120` |
| `push` | the standard button, with the theme's padding and density: `push "Save" @save`. `button` is a free box the stylesheet shapes |
| `check`, `toggle`, `radio`, `slider`, `spin`, `select` | the standard controls: `check flag "label"`, `radio state "value" "label"`, `slider state 0 100 "name"`, `select state "name" "a" "b"` |
| `@name(value)` | what a button or control does: an `on` name, or `set(state, value)` / `flip(state)` |
| `if` / `else`, `each x in list`, `each i, x in [..]` | conditions and lists; `list name(fields) = []` is filled by the program |
| `part name(params)`, `slot` | a reusable piece; `slot` is where the caller's lines go |
| `state`, `const`, `use`, `on` | values the program reads and writes, texts with holes, other files, actions |

- **Checked at build time**: `pagec` reports a wrong name, type or count as `file:line:col: message` and writes nothing. It also
  writes one `set_` / `get_` function per state and one `ON_` constant per action, so the Firn side cannot misspell them.
  `tools/fui/pages.sh <folder>` does this for every page of a folder, `fui build` runs it, and `--check` fails when a generated
  file is stale.
- **Live**: `watch` reads the page and its `use`d files again when they change. A file with a finding is reported and the window
  stays. Not covered: a new `state` or `on` gets its first value and no handler until the program is rebuilt; assets and message
  catalogs are read at build time.
- **Keyboard and names**: only a button or a control takes `@`; its text is its accessible name. A clickable picture is a button around an `image`, named by `label=`.
- **Without `fui.app`**: implement `pagehost.Host` (`put`, `close`), or use `pagebare` on a bare scene.
- **Size**: the standard controls come with `pagewidgets`, which the generated module imports only when the page has one. A
  program that uses `pageview.create` itself calls `pagewidgets.install(v)`; the first control added by a live reload needs a
  rebuild.
- **A rebuild keeps what the user holds**: focus, hover, a running transition, a dragged slider, an open drop-down, the
  scroll position, and in text fields text, caret, selection, undo and input-method composition. An element is known by
  what its line says (word, first value, action, fixed classes) among the equal lines beside it; a list row by its field
  `id` or `key`, else by its first field. So give lists a field that names the row. A window built in code gets the same
  with `app.rebuild_begin` / `app.rebuild_end` and `scene.node_set_ident`.
- **Text fields** are those of `fui.app` (selection, clipboard, input method, screen reader). At most 16.
  The page app uses `app.on_edit`, so a program with a page must not set it itself.
- **Limits**: one page per window, the page owns the window's content.

Text and `svg` with `currentColor` take their `color` from the sheet, a photo fills its box (`object-fit: cover`). As in HTML, a
transparent layer over the page takes the pointer: keep it as small as what it shows (`align-self: flex-end`). Examples:
`examples/fui_apps/explorer` (a file explorer in glass) and `examples/fui_controls` (a settings window).

## How it fits the app

```
#[allow_escape]
fn main(start: u64) -> i32 {
    let a: *mut app.App = app.window("demo", 1100, 700)
    app.set_min_size(a, 800, 400)
    var live: fss_live.Live = fss_live.live_new()
    fss_app.attach(a, &live, "app.fss")
    fss_app.cls(a, app.card(a), "card")
    ...
}
```

- **No runtime parsing in the frame.** `load` turns the text into `sheet` rules once; the frame only resolves rules like before. The scene memo fingerprints the rule bytes, so a changed rule restyles exactly the nodes that match.
- **Hot reload**: `attach` reserves the rule range of the file plus 16 spare slots at a fixed position in the app's sheet (indices of other rules stay valid). `fss_live.live_poll` runs from the app's wake tick every 250 ms and looks again 30 ms after it saw a change: a file counts when two looks agree. Errors go to stderr as `line:col: message`. Measured in a real window with the explorer example at 1920x1080 (`tools/fui/sheetreload.py`, server load 64): 474 and 538 ms from the save to the changed pixel (medians of two runs of 10). A file with errors is reported and the previous look stays. Source changes (layout code) go through `fui dev` (rebuild + restart); `firn run --watch` is not implemented here.
- **Parser reuse**: `css.tok` (the Certus tokenizer, GC-free) is reused. `css.cv` was not: it builds `gc class` trees over the browser DOM string chains, which is the opposite of cold-start friendly; the statement scan, the value atoms and the property map are small (2663 lines for everything including live reload and glue, against 6982 lines of tok + cv + sel + cascade of the browser engine).

## Measurements (this server, release-fast, load was high, so only ratios are meaningful)

| What | Value |
|---|---|
| demo sheet | 1030 bytes, 11 rules, 12 lines (`examples/fui_apps/fss_demo/fss_demo.fss`) against 80 lines of structure code in `main.fi` |
| load of that sheet (parse + build rules) | 134 us per load, 1000 loads in 134 ms; paid once at start and per reload, never per frame |
| code size of the reader | sheet only: 250272 bytes, sheet + reader (tokenizer, file read, reader): 404008 bytes, so about 154 KB |
| resize sweep of the demo, 400..2000 x 300..1200, step 50 | 425 sizes at or above the 800 x 400 floor, 0 findings |
| not measured | time to first frame and frame time before/after (the reader does not run in the frame; no baseline app without a sheet exists), the FleiLauncher rebuild in fss (the C5 branch is not in main yet) |

## Alternatives

| | Only building blocks | fss on top (chosen) | Full Certus CSS engine in the window |
|---|---|---|---|
| Design change | edit code, rebuild, restart | edit one line, window updates in under 0.5 s | same as fss |
| New code | none | 2663 lines, no change to widgets | DOM for every widget (`browser.node`), cascade, box layout and painting of the engine; the engine files alone are 6982 lines |
| Start time | no cost | 0.13 ms for a 1 KB sheet (measured) | style resolution over a DOM tree on every change; estimate, not measured: milliseconds for a page-sized tree |
| Memory | none | fixed arrays: sheet 128 rules, 32 variables of 24 atoms (a few tens of KB, stack/static) | DOM + computed style per node on the GC heap; estimate, not measured |
| Risk | slow design loop | CSS subset surprises people (`margin` missing) | two layout systems in one window, `lay.fi`/`flex.fi` would be bypassed (the Boss rule: no second layout system) |
| Fit to the Boss rule (general UI goes into fUi) | yes | yes: everything is in `lib/fui`, apps add nothing | no |

## Interaction defaults (audit, automatic)

The retained widgets (`widget.fi` kinds drawn through `ctl_anydraw.draw_any`) had no cursor zone at all and several kinds drew no hover or press change. `tools/fui/interact_main.fi` draws every interactive kind in the five states with the real renderer and compares pixels, and asks `cursorreq` what the cursor is over the widget. Before the fix (the first run of the tool):

| kind | hover | press | focus ring | disabled | pointer cursor | not-allowed cursor |
|---|---|---|---|---|---|---|
| button | ok | ok | ok | ok | **missing** | **missing** |
| toggle | ok | **missing** | ok | ok | **missing** | **missing** |
| checkbox | **missing** | **missing** | ok | ok | **missing** | **missing** |
| radio | **missing** | **missing** | ok | ok | **missing** | **missing** |
| textbox | **missing** | n/a | ok | ok | **missing** | **missing** |
| slider | ok | ok | ok | ok | **missing** | **missing** |
| dropdown | **missing** | **missing** | ok | ok | **missing** | **missing** |
| tab | ok | **missing** | ok | ok | **missing** | **missing** |
| tile | ok | ok | ok | ok | **missing** | **missing** |

Fix: `lib/fui/widgetcursor.fi`, called after every widget draw: a pointer zone for enabled clickable kinds, a text zone for the text box, a not-allowed zone for disabled ones, and a translucent state layer (22/255 hover, 44/255 press) for the kinds that drew none (hover: checkbox, radio, dropdown, textbox; press: toggle, checkbox, radio, dropdown, tab). After the fix every cell of the table is ok, and `tools/fui/run.sh` (section FSS) fails when a cell is missing again. The immediate-mode kit widgets register their zones and states through `hotreg.fi` as before.

Not covered by the audit (open): the slide of the toggle knob and the 120..150 ms colour blend (`anim.fi` has the tween registry, a frame-timed probe is still missing), and `prefers-reduced-motion` (`app_reduced_motion` exists on the app; the probe does not assert that each transition obeys it).

## Resize check

`appcheck.fi` walks the laid out scene and counts siblings that overlap (more than 2 px both ways), children that leave their parent or the window, children wider than the parent's content box (padding intrusion) and single-line text that is narrower than it measures. `appsweep.fi` runs it at every size of 400..2000 x 300..1200 (`--resize-step N`, default 50) for any `fui.app` program that ends in `appshot.finish`:

```
fss_demo --theme dark --resize-check [--resize-step 50]
RESIZE FAIL 400x1000 overlap=0 outside=1 clipped=0 padding=1 node=1
RESIZE sizes=170 failing=13 suggested_min=800x400
```

The first run of the demo (no floor) failed at 13 of 170 sizes (step 100) and suggested 800 x 400. `app.set_min_size(a, w, h)` now sets a **layout floor**: below it the content is laid out at the floor instead of being squeezed, and the sweep skips those sizes. The operating system minimum (X11 `WM_NORMAL_HINTS`, Win32 `WM_GETMINMAXINFO`) is **not** set by this change; it is the open follow-up in the window backends. The FleiLauncher screens are not part of the sweep yet because `examples/fleilauncher_ui` is not in main; any app that uses `appshot.finish` joins with `--resize-check`.

## Open

- `@keyframes`, `firn run --watch`.
- OS level minimum window size per backend.
- Animation and reduced-motion probes for the toggle family.
- FleiLauncher rebuilt with one `.fss`, the five one-line design changes with screenshots, golden screenshots of the sheet look, a64/WASM/wine samples: not done in this run.
- Compiler bug found: `static mut X: S = S { ptr_field: 0 as *mut T }` makes firnc recurse until its stack is gone (workaround: plain `u64` statics, as `fss_app.fi` does).
