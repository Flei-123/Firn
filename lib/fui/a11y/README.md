# lib/fui/a11y

Parts of the accessibility tree `lib/fui/a11y.fi` (the public door).

- `a11y_range.fi`: real value ranges and units of sliders and progress bars.
- `a11y_rowdesc.fi`: the description of a virtual list row (detail and card lines).
- `a11y_scroll.fi`: percent, visible share and steps of a scrollable viewport (UIA ScrollPattern).

Callers: `fui.a11y`. Test: `tools/fui/a11y_main.fi`; row descriptions: `tools/fui/uia_main.fi`, `tools/fui/orca/run.sh`.
Scrolling: `tools/fui/uiascroll_main.fi` (run by `tools/fui/uiacom.sh`, Wine).
