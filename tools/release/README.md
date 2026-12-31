# tools/release

Release channels for the toolchain (`firn update`).

- `publish.sh`: build the archives (linux-x86_64, windows-x86_64) and write the channel manifest.
- `manifest.py`: manifest writer, version check, retention of old versions.
- `gate.sh`, `known_red.txt`: gate for the `stable` channel.
- `install.sh`: POSIX bootstrap (Linux); adds `~/.firn/bin` to the shell profiles and stops early when `ld` is missing.
- `newcomer.sh` (+ `window_check.py`): the stranger's 5-minute path from a local package in an empty HOME (merge check `newcomer`).
- `windows/`: Windows archive content and installer.
- `nightly/`: automatic nightly publish (systemd timer, gates, smoke program).

Docs: `docs/TOOLCHAIN.md`. Tests: `tools/toolchain/run.sh`.
