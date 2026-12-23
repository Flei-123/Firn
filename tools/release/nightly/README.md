# tools/release/nightly

Automatic nightly publish (`firn-nightly.timer`, 03:30 Europe/Vienna).

- `nightly.sh`: fetches `origin/main`, exits when the nightly channel already has that version, builds `firnc` (Linux and Windows) in a fresh worktree through `heavy`, runs the gates, publishes with `tools/release/publish.sh --channel nightly`, prunes old versions, runs `firn update` on the server and writes `reports/nightly-<date>.md` (green or red). Worktree and temp files are removed on exit; logs live in `/root/jarvis/data/firn-nightly/logs`.
- After a publish `nightly.sh` starts `tools/gate/full_report.sh` in its own unit (`firn-full-suite-<date>`): every `test.sh` stage, result in `reports/full-suite-<date>.md`; it blocks nothing.
- `gates.sh`: `cargo test --release`, fixpoint stages, `smoke.sh`, `tools/toolchain/run.sh` (with the Windows archive checks). A red gate means no publish.
- `smoke.sh` / `smoke.fi`: hello, `println`, `int.parse`, `match` expression, `??`, f-string `+=`, `Console.WriteLine`.
- `firn-nightly.service` / `.timer`, `install.sh`: install to `/usr/local/lib/firn-nightly` and `/etc/systemd/system`, enable the timer. Run `install.sh` again after changing `nightly.sh`.

Environment: `FIRN_NIGHTLY_REF` (default `origin/main`), `FIRN_NIGHTLY_REPO`, `FIRN_NIGHTLY_OUT`, `FIRN_NIGHTLY_KEEP` (versions kept per channel, default 14).
Manual run: `systemctl start firn-nightly.service`; result: `journalctl -u firn-nightly` and the report file.
Docs: `docs/TOOLCHAIN.md`.
