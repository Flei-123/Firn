# tools/fui/orca

The Linux screen reader gate with a real Orca: Orca, at-spi2-registryd, D-Bus and Xvfb run in a
throwaway container, `tools/fui/atspilive_main.fi` is operated with the keyboard, and Orca's debug
log shows what would be spoken (no audio).

- Entry: `run.sh` (host) -> `session.sh` (in the container) -> `drive.py` (keys and checks).
- `orca_unbuffered.py` starts Orca with a line-buffered debug log, else `drive.py` reads utterances late.
- `ORCA_BUILD=1` builds the image from `Dockerfile` once (network); `docker rmi fui-orca:tmp` removes it.
- Related: `tools/fui/atspi.sh` checks the same bridge with its own D-Bus client, without Orca.
