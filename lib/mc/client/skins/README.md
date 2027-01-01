# lib/mc/client/skins — whose skin is drawn

`feature.fi` hands out the sheet sprite of a texture URL (heads) and the skin of a player by UUID: the profile textures of
the player list once downloaded, else the default skin of the user's jar. A finished download rebuilds what was drawn with
the stand-in. Gate: `tools/mc/play/run_head_skins.sh`.
