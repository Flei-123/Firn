# Ridgeline

A trail guide that looks like a printed survey map. It exists to show that fUi can carry a
look of its own, far from the Windows 11 templates next door.

## Design brief

- **Product:** a pocket guide to the marked routes of one (invented) mountain district: pick a
  walk, read its map and height profile, record it, keep a logbook.
- **Mood:** field paper, legend boxes, ink and one blaze-orange route. Calm, precise, outdoors.
- **Palette** (`light.theme` / `dark.theme`, the only place colours are written down): day =
  warm paper `#F2ECDD`, forest ink `#17261C`, blaze `#A63A0A`; night = deep pine `#0E1815`,
  paper-white ink `#EDE6D2`, blaze `#FF8A47`. Every text pair passes 4.5:1 (checked by the test).
- **Type** (Inter, real cuts, `survey_type.fi`): 46 Bold display, 32 Bold title, 26 Bold figures,
  18 SemiBold heading, 15 Regular body, 13 Medium small, 12 Bold tracked map labels.
- **Shapes:** square corners, 2 px ink rules, segmented legend boxes. Difficulty is a shape
  (circle, square, triangle) plus a word, never colour alone.
- **Depth:** no blur. A raised thing is a second sheet with a hard offset shadow.
- **Motion:** 320 ms (the theme's `motion`; 0 turns it off). A trail page slides in from the
  right on the phone, lifts on the desktop, and its route draws itself from the trailhead.
- **Artwork:** drawn from the trail's index by `terrain.fi`; no picture files.

## Code

- `main.fi` entry; flags `--tab N`, `--trail N`, `--open` next to `--theme`, `--size`, `--shot`
- `trail_app.fi` callbacks of `fui.screen`; `trail_state.fi` state and every action
- `trail_view.fi` desktop / phone frame (phone below 720 design px)
- `trail_list.fi`, `trail_detail.fi`, `log_page.fi`, `nav_bar.fi` the views
- `terrain.fi`, `map_shapes.fi`, `elevation.fi`, `grade_mark.fi` drawing
- `survey_look.fi` theme files, `survey_type.fi` type scale, `survey_ui.fi` frames and hit areas
- `trail_data.fi` sample content

## Tests

- `ridgeline_check_main.fi` themes, every control, scrolling and the transition
- `tools/fui/ridgeline_golden.sh` six views against `tools/fui/golden/ridgeline/`
  (`--update` rewrites them after an intended change)

Both run in `tools/fui/run.sh`.
