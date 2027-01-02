# tools/release

Release channels for the toolchain (`firn update`).

- `publish.sh`: build the archives (linux-x86_64, windows-x86_64) and write the channel manifest.
- `manifest.py`: manifest writer, version check, retention of old versions.
- `gate.sh`, `known_red.txt`: gate for the `stable` channel.
- `install.sh`: POSIX bootstrap (Linux); adds `~/.firn/bin` to the shell profiles and stops early when `ld` is missing.
- `newcomer.sh` (+ `newcomer/`): the stranger's 5-minute path on Linux and Windows, from a package of HEAD or from the published channel (`--live`).
- `windows/`: Windows archive content and installer.
- `nightly/`: automatic nightly publish (systemd timer, gates, smoke program).

Docs: `docs/TOOLCHAIN.md`. Tests: `tools/toolchain/run.sh`.
