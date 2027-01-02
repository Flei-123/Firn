#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""measure.py OUT.json: runs INSIDE the container. The figure that counts is
the CPU time per request: requests per second swing by a factor of two on a
busy machine. Servers take turns within a round, all with the same cores and
priority."""
import json
import os
import shutil
import sqlite3
import statistics
import subprocess
import sys

from servers import CORE_COUNTS, HEALTH_ONLY, SERVERS, Running, available

PORT = 9200
BASE = "http://127.0.0.1:%d" % PORT
WORK = "/out/work/measure"
# The databases live on the container's tmpfs: a sync costs nothing there, for
# any server, so the figure is the server's own work. DB_DIR=/out/work/measure
# puts them on the real disk.
DB_DIR = os.environ.get("DB_DIR", "/tmp/measure")
SEED, DB = DB_DIR + "/seed.db", DB_DIR + "/bench.db"
LINKS = 10000
CONNECTIONS = 64
SECONDS = float(os.environ.get("SECONDS_PER_RUN", "2"))
ROUNDS = int(os.environ.get("ROUNDS", "5"))
SERVER_CORES = {1: os.environ.get("CORE_ONE", "0"), 4: os.environ.get("CORE_FOUR", "0-3")}
LOAD_CORES = os.environ.get("LOAD_CORES", "4-11")

SCENARIOS = {
    "health": (["/health"], "200"),
    "stats": (["--urls-from-file", WORK + "/u-stats"], "200"),
    "redirect": (["--urls-from-file", WORK + "/u-redirect"], "302"),
    "create": (["-m", "POST", "-T", "application/json", "-d",
                '{"url":"https://exemplo.com.br/pagina/nova?utm_source=teste"}', "/links"], "201"),
}


def seed():
    os.makedirs(WORK, exist_ok=True)
    os.makedirs(DB_DIR, exist_ok=True)
    if os.path.exists(SEED):
        os.remove(SEED)
    db = sqlite3.connect(SEED)
    db.execute("CREATE TABLE links(code TEXT PRIMARY KEY, url TEXT NOT NULL, clicks INTEGER NOT NULL DEFAULT 0)")
    db.executemany("INSERT INTO links(code, url) VALUES(?, ?)",
                   (("L%06d" % i, "https://exemplo.com.br/pagina/%d?utm_source=teste" % i)
                    for i in range(1, LINKS + 1)))
    db.commit()
    db.close()
    codes = ["L%06d" % ((i * 7919) % LINKS + 1) for i in range(LINKS)]
    with open(WORK + "/u-stats", "w") as f:
        f.write("\n".join("%s/links/%s/stats" % (BASE, c) for c in codes))
    with open(WORK + "/u-redirect", "w") as f:
        f.write("\n".join("%s/%s" % (BASE, c) for c in codes))


def fresh_database():
    for suffix in ("", "-wal", "-shm", "-journal"):
        if os.path.exists(DB + suffix):
            os.remove(DB + suffix)
    shutil.copyfile(SEED, DB)


def load(arguments, seconds):
    command = ["taskset", "-c", LOAD_CORES, "/src/oha/bin/oha", "--no-tui", "--output-format", "json",
               "-z", "%ss" % seconds, "-c", str(CONNECTIONS), "-r", "0"]
    command += [BASE + a if a.startswith("/") and not a.startswith(WORK) else a for a in arguments]
    return json.loads(subprocess.run(command, capture_output=True, check=True).stdout)


def one_scenario(server, name, scenario, record):
    arguments, want = SCENARIOS[scenario]
    before = server.cpu_seconds()
    result = load(arguments, SECONDS)
    used = server.cpu_seconds() - before
    seen = result["statusCodeDistribution"]
    good = seen.get(want, 0)
    if good == 0 or good != sum(seen.values()):
        print("WARNING %s %s: %s %s" % (name, scenario, seen, result.get("errorDistribution")), flush=True)
    if good:
        record("us", used * 1e6 / good)
        record("rps", good / result["summary"]["total"])
        record("p99_ms", result["latencyPercentiles"]["p99"] * 1000)


def one_server(name, cores, collected):
    fresh_database()
    server = Running(name, cores, PORT, DB, SERVER_CORES[cores])
    def record(key, value):
        collected.setdefault(key, []).append(value)
    try:
        record("idle_mb", server.memory_mb("VmRSS"))
        collected["backend"] = server.backend()
        scenarios = ["health"] if name in HEALTH_ONLY else list(SCENARIOS)
        load(SCENARIOS["health"][0], 0.5)  # warm up
        for scenario in scenarios:
            one_scenario(server, name, scenario,
                         lambda key, value, s=scenario: record("%s.%s" % (s, key), value))
        record("peak_mb", server.memory_mb("VmHWM"))
    finally:
        server.stop()


def summarize(collected):
    out = {}
    for key, values in collected.items():
        if key == "backend":
            out[key] = values
        else:
            out[key] = {"med": statistics.median(values), "min": min(values), "max": max(values)}
    return out


def table(results, names):
    for cores in CORE_COUNTS:
        print("\nCPU microseconds per request, %d core(s): median (min-max)" % cores)
        for scenario in SCENARIOS:
            for name in names:
                x = results.get("%s.%d" % (name, cores), {}).get(scenario + ".us")
                if x:
                    rps = results["%s.%d" % (name, cores)][scenario + ".rps"]["med"]
                    print("  %-9s %-13s %7.1f (%.1f-%.1f)  %8.0f req/s" %
                          (scenario, name, x["med"], x["min"], x["max"], rps))
    print("\nmemory, idle / peak MB, and waiting mechanism")
    for key, x in results.items():
        print("  %-16s %6.1f / %6.1f  %s" % (key, x["idle_mb"]["med"], x["peak_mb"]["med"], x["backend"]))


def main():
    seed()
    names = [n for n in SERVERS if available(n)]
    print("measuring", ", ".join(names), flush=True)
    collected = {}
    for round_number in range(ROUNDS):
        for cores in CORE_COUNTS:
            turn = [n for n in names if cores in SERVERS[n]]
            shift = round_number % len(turn)
            for name in turn[shift:] + turn[:shift]:
                try:
                    one_server(name, cores, collected.setdefault("%s.%d" % (name, cores), {}))
                except (RuntimeError, subprocess.CalledProcessError) as failure:
                    print("WARNING %s.%d: %s" % (name, cores, failure), flush=True)
        print("round %d of %d done" % (round_number + 1, ROUNDS), flush=True)
    results = {k: summarize(v) for k, v in collected.items() if "idle_mb" in v}
    with open(sys.argv[1], "w") as f:
        json.dump(results, f, indent=1)
    table(results, names)


if __name__ == "__main__":
    main()
