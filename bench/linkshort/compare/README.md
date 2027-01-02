# bench/linkshort/compare

The link shortener of [blood-bench](https://github.com/raniellimontagna/blood-bench)
in Firn, Blood, Rust axum and Rattle, built and measured on one machine.

    /root/jarvis/bin/heavy bash bench/linkshort/compare/run.sh result.json
    BEFORE=74751e937 WORK=/tmp/cmp ...     # also measure an older Firn server

Needs Docker, cargo and the Firn compiler of this checkout. About 15 minutes
the first time. Foreign compilers and programs are only downloaded on the host
(pinned versions, release checksums); they are built and run as `nobody` in a
container without network. seccomp is off there because Docker blocks
io_uring, which Blood uses.

| file | job |
|---|---|
| `run.sh` | the whole run |
| `fetch.sh` | downloads at pinned versions |
| `build.sh` | builds Rust, Blood and Rattle (in the container) |
| `contract.sh` | blood-bench's 46 checks against each server |
| `measure.py`, `servers.py` | the load runs; how each server is started |
| `health_threads.fi` | `/health` on `http.serve_threads` |
| `results-2027-01-02.json` | the run of 02.01.2027 on the JARVIS server (64 cores, load about 100) |

The databases live on a tmpfs in the container, so the figures show each
server's own work. `DB_DIR=/out/work/measure` measures on the real disk, where
every commit of `lib/db` waits for its sync.

**Read the CPU time per request.** Requests per second swing by a factor of two
on a busy machine. Servers take turns within a round on the same cores.

On four cores `api.fi` runs once per core (`shared`), because it is single
threaded; `firn-threads` is one process with four threads and `/health` only.
Open: give `api.fi` one store per worker and use `serve_threads`.
