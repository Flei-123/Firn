# lib/mc/client/subtitles — the "Show Subtitles" overlay

| File | Job |
|---|---|
| `list.fi` | lines: one per translation key, 3 s life, grey fade, arrow side (pure) |
| `keys.fi` | sound event -> subtitle key from the packs' `sounds.json` |
| `feature.fi` | reads the sounds that started (`mc_audio` → `mc_heard`) and draws the overlay |

Hooked in by `cl_features`. Without vanilla sounds (no `sounds.json` with subtitles) nothing is shown.
Tests: `tests/8241_mc_subtitles.fi`.
