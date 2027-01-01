# lib/mc/skins — profile textures

- `textures.fi`: the base64 `textures` property of a game profile -> skin URL, arm width, cape URL; which hosts count.
- `cache.fi`: the skin files on disk and the download job that fills them.

Used by `lib/mc/client/skins/` (players and heads) and `mc_skin_fetch.fi` (own skin at join).
Test: `tests/8222_mc_skin_textures.fi`, gate `tools/mc/play/run_head_skins.sh`.
