# tools/cpubaseline

Gate for the SSE2 baseline of `lib/`: newer instructions only behind a `std.cpu` question, and the
vector libraries run under `qemu-x86_64 -cpu qemu64`. Called by `tools/gate/quick.sh` (`checks.list`).
