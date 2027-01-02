# lib/fui/atspi

The AT-SPI bridge (Linux screen readers) behind the public door `lib/fui/atspi.fi`.

| file | task |
|---|---|
| `at_state` | constants, object references, the bridge record |
| `at_connect` | joining the accessibility bus |
| `at_path` | D-Bus object paths |
| `at_model` | tree, names, values |
| `at_roles` | roles and state bits |
| `at_table` | Table and TableCell |
| `at_props` | interface list, extents, properties |
| `at_serve` | method calls and dispatch |
| `at_text` | Text |
| `at_etext` | EditableText and the clipboard methods |
| `at_events` | per-frame diff of the tree, window and announcement events |
| `at_rows` | events of virtual list and table rows |
| `at_signal` | wire form of a signal |
| `at_window` | window loop (acting on nodes: `fui/app/app_a11y_act.fi`, shared with the web) |

Reply signatures must match libatspi exactly: several out arguments are "ii", not the struct "(ii)".

Tests: `tools/fui/atspi.sh` (own D-Bus client), `tools/fui/atspiset.sh`, `tools/fui/orca/run.sh`
(libatspi and a real Orca).
