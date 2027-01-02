# lib/mc/assetfetch

Gets the Minecraft files of the user's own game version from Mojang, with consent, when no client jar is on the device, and the server jar for
the dedicated server (`lib/mc/dedi/dd_gamejar.fi`, consent in `eula.txt`).

- `meta.fi`: version manifest and version JSON (test `tests/8380_mc_assetfetch_meta.fi`).
- `fetch.fi`: sha1-checked download into the launcher layout below `$HOME/.minecraft`; a second run resumes.
- `screen.fi`: consent and progress screen; `demos/mcplay` calls `fetch_offer` before the title screen when
  `MCPLAY_ASSET_FETCH=1` (set by `tools/mc/android/env.txt`).

Gates: `tools/mc/play/run_assetfetch.sh`, `tools/mc/server/serverjar_run.sh`. `MCPLAY_FETCH_MANIFEST` / `MCPLAY_FETCH_OBJECTS` redirect it to a local mirror.
