"""Entry point inside the sandbox: measures one language and prints one JSON document."""
import json
import os
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import compile as compile_phase  # noqa: E402
import runtime  # noqa: E402
import safety  # noqa: E402
from toolchains import LANGUAGES  # noqa: E402

PHASES = {"runtime": runtime.run, "safety": safety.run, "compile": compile_phase.run}


def main():
    language = LANGUAGES[sys.argv[1]]
    phases = sys.argv[2].split(",")
    suite = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    version = subprocess.run(language.version_command(), capture_output=True, text=True,
                             env=language.environment("/tmp"))
    results = {"version": (version.stdout or version.stderr).splitlines()[0],
               "load_start": os.getloadavg()}
    for phase in phases:
        print(f"{language.name}: {phase}", file=sys.stderr, flush=True)
        results[phase] = PHASES[phase](language, suite)
    results["load_end"] = os.getloadavg()
    json.dump(results, sys.stdout, indent=1)


if __name__ == "__main__":
    main()
