# tools/gc_meas

Measuring programs for the collector: pause times, fragmentation, finalizer and throughput cost.

- Entry points: `run.sh` (pauses and fragmentation, by hand), `r53_pauses.sh` (old A/B against a base commit). The other programs are built and run individually.
- Gate: `check.sh` builds every `*.fi` here; `test.sh` runs it next to `tools/gc_certus`.
