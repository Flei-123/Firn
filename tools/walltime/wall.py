import re
import statistics
import subprocess
import sys
import time

SAMPLE_SECONDS = 0.6
TIME_PATTERN = re.compile(r"us=(\d+)")


def cpu_times():
    times = {}
    for line in open("/proc/stat"):
        if line.startswith("cpu") and line[3].isdigit():
            fields = list(map(int, line.split()[1:]))
            times[int(line.split()[0][3:])] = (sum(fields), fields[3] + fields[4])
    return times


def siblings(cpu):
    text = open(f"/sys/devices/system/cpu/cpu{cpu}/topology/thread_siblings_list").read().strip()
    return [int(x) for x in re.split("[,-]", text)]


def quietest_cpu():
    before = cpu_times()
    time.sleep(SAMPLE_SECONDS)
    after = cpu_times()
    busy = {c: 1 - (after[c][1] - before[c][1]) / max(1, after[c][0] - before[c][0]) for c in after}
    best = min(sorted(busy), key=lambda c: max(busy[s] for s in siblings(c)))
    return best, max(busy[s] for s in siblings(best))


def run_once(cpu, path):
    out = subprocess.run(["nice", "-n", "-20", "taskset", "-c", str(cpu), path], capture_output=True, text=True).stdout
    return int(TIME_PATTERN.search(out).group(1)) / 1000.0


def percentile(values, share):
    return sorted(values)[int(len(values) * share)]


def report(bins, results, rounds):
    base = bins[0][0]
    for name, _ in bins:
        values = results[name]
        ratios = [values[i] / results[base][i] for i in range(rounds)]
        print(
            f"{name:16s} median {statistics.median(values):7.1f} ms  min {min(values):7.1f}  "
            f"p10 {percentile(values, 0.1):7.1f}  ratio-vs-{base} median {statistics.median(ratios):5.3f}  "
            f"p25 {percentile(ratios, 0.25):5.3f}"
        )


def main():
    rounds = int(sys.argv[1])
    bins = [arg.split("=", 1) for arg in sys.argv[2:]]
    cpu, sibling_busy = quietest_cpu()
    results = {name: [] for name, _ in bins}
    load_before = open("/proc/loadavg").read().split()[0]
    for _ in range(rounds):
        for name, path in bins:
            results[name].append(run_once(cpu, path))
    load_after = open("/proc/loadavg").read().split()[0]
    print(f"cpu {cpu} (sibling busy {sibling_busy:.2f}), load {load_before} -> {load_after}, rounds {rounds}")
    report(bins, results, rounds)


if __name__ == "__main__":
    main()
