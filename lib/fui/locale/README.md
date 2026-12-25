# lib/fui/locale

The text tables of the one catalogue of the toolkit's built-in texts.

## Entry point

`lib/fui/uistr.fi` embeds these files and looks texts up with `uistr.t(key, english)`. Words used in several places
are functions in `lib/fui/uiwords.fi`.

## Files

| File | Content |
|------|---------|
| `ui.en.opmsg` | English texts that have no call site of their own (context menu actions) |
| `ui.de.opmsg` | German, every key |
| `ui.ar.opmsg` | Arabic, every key; not reviewed by a native speaker |

One `key = value` per line; quotes keep leading or trailing spaces.

## Tests and gates

`tools/fui/uistr_audit.py` (every key in all three languages, no dead keys, no user-visible literal outside the
catalogue except those listed in `tools/fui/uistr_allow.txt`) and `tools/fui/uistr_main.fi`, both through
`tools/fui/run.sh`.
