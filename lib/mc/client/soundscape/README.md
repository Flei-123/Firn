# lib/mc/client/soundscape — music, jukeboxes, ambience, cave sounds

Installed by `cl_features` (`feature.install`). `MCPLAY_SOUNDSCAPE_OFF=1` switches it off (negative control of the gate),
`MCPLAY_AMBIENT_X=n` makes the cave mood n times faster (tests only).

| File | Job |
|---|---|
| `feature` | packets (level events 1010/1011, boss bar, biome tags, stop sound), tick, reset, close |
| `music_rules` | which music fits and when it starts (1.20.1 `MusicManager`), pure |
| `music` | reads the situation from the client and runs the rules |
| `jukebox` | records by block position, distance volume, "Now Playing" |
| `biome_sounds` | music / loop / additions / mood of a biome from the server's registry codec |
| `ambience`, `mood` | biome loops with cross fade, additions, cave mood (`mood` is pure) |
| `water` | under water loop and additions, bubble columns |
| `catalog`, `library` | `sounds.json` picks; OGG bytes from packs or the installation's asset objects |
| `voice`, `pool`, `play` | long sounds streamed into the audio engine |

Long sounds are streamed, short ones come from the event bank (`mc_audio`). Splash sounds are in `mc_snd_use`.

Tests: `tests/8440_mc_music_rules.fi`, `tests/8441_mc_mood_catalog.fi`, gate `tools/mc/play/run_soundscape.sh`.
