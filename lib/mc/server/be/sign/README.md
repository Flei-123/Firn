# sign

Signs and hanging signs of the server: state, save/wire format, editor and right click.

- `sign_data.fi`: two sides (4 lines as JSON text, dye, glow), wax, current editor. Lives in `be_store.Record.sign`.
- `sign_nbt.fi`: `{front_text, back_text, is_waxed}`; used by the save file, saved chunks and `be_sync.fi`.
- `sign_side.fi`: which side a player looks at.
- `sign_edit.fi`: editor packet, `update_sign`, editor lock.
- `sign_use.fi`: dye, glow ink sac, ink sac, honeycomb, opening the editor.

Callers: `play/play_place.fi` (place, click), `play/play_packets.fi` (`update_sign`). Gate: `tools/mc/server/signs_run.sh`.
