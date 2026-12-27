# Harness

Runs inside the container. Entry point: `measure.py <language> <phases>` (called by `../run.py`),
phases `runtime`, `safety`, `compile`. `toolchains.py` is the language registry, `project.py`
generates the large project, `proc.py` measures time and memory.
