# fUi theme format, version 1

One file format for fUi programs and XoffiOS/OrientOS. UTF-8 text, one
`key = value` per line, `#` or `;` starts a comment line.

```
format = 1              # first setting; without it: an old fUi theme file
name = Harbour
author = Mara
mode = auto             # light | dark | auto (auto = follow the system)
shape = fluent          # fluent (default) | osum | classic
accent = #0A5CA8
r_button = 6            # corners
glass = 1               # 0 off | 1 subtle | 2 strong
motion = 120            # ms
focus_w = 2

[light]                 # on top of the settings above, light variant only
base = #E4E4E4
[dark]
accent = #479EF5

[system]                # for the operating system; apps ignore it
taskbar_alpha = 70
```

## Keys

- Top only: `format`, `name`, `author` (48 bytes each), `mode`, `shape`.
- Colours (`#RRGGBB`, `RRGGBB`, `0xRRGGBB`): `base surface surface_raised button
  button_hover button_active field field_focus border separator text text_muted
  text_disabled text_on_accent accent selection selection_text error warning
  success`. `text_on_accent`, `selection` and `selection_text` are derived from
  `accent` unless set.
- Artwork colours of an app: `art.<name>` (name up to 24 bytes).
- Lengths in design points (range): `r_window r_panel r_button r_field sp_xs sp_s
  sp_m sp_l pad_x pad_y gap shadow_r` (0..64), `border_w` (0..8), `focus_w`
  (1..8), `sep_strength` (0..100), `ctrl_h` (16..96), `row` (12..96), `font`
  (8..48), `motion` (0..2000), `shadow` (0..255), `glass` (0..2), `ripple` (0..1),
  `glass_kind` (0 acrylic, 1 liquid).
- `[system]`: keys `[a-z0-9_]`, values letters, digits, space and `# _ . -`
  (never a path). XoffiOS uses `scheme dark_scheme shape accent edge align radius
  taskbar_alpha window_alpha taskbar_blur`.

A theme changes the built-in light or dark set; what it does not name stays.

## Versions

A reader refuses unknown keys and sections in files of its own version (a typo
must show up). In a file with a **higher** `format` it skips them; known keys keep
their ranges and the contrast check. A new key therefore needs a new version.

## Safety (themes come from strangers)

A theme is refused as a whole when: it is over 16 KiB, 512 lines, 256 bytes per
line or 256 settings; it holds control bytes or broken UTF-8; a value is out of
range; a text pair is under 4.5:1; disabled text is not weaker than normal text;
the three button surfaces are not three; or a field or button has the fill of its
ground (see `themecheck.fi`). With `mode = auto`, or without `mode` in a format
file with `[light]`/`[dark]`, both variants must pass. There is no key for a
path, a file, a URL or code.

## OrientOS `*.preset`

`themeact.act_import` converts it, with the scheme files from the folder given.
The scheme ramp becomes `[light]`/`[dark]` colours (repaired where fUi's rules
are stricter), `radius` the four `r_*`, `taskbar_blur` `glass`; every preset
setting is also kept under `[system]`.

## Where themes live

`<config>/fui/themes/<id>.theme`, the active id in `<config>/fui/active`
(`~/.config/fui`, `%APPDATA%\fui`; `FUI_THEME_DIR` overrides). Every fUi window
on Linux and Windows follows `active` within about a second. Android (sandboxed
apps), the web (no files) and OrientOS (own settings) do not follow it yet.
