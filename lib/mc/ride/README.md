# lib/mc/ride — physics of what the local player rides

Client side authority of 1.20.1: the boat and the land mounts are simulated here and reported with Vehicle Move; minecarts
and other vehicles stay with the server. `body` is the shared collision move, `boat` and `mount` the two movement models.
Caller: `lib/mc/client/cl_riding.fi`. Gate: `tools/mc/play/run_riding.sh`.
