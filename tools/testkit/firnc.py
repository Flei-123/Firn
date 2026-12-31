# SPDX-License-Identifier: MPL-2.0
# tools/testkit/firnc.py -- the Python side of tools/testkit/firnc.sh.
import os

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))


def firnc():
    """FIRNC if the caller set it, else the compiler built in this checkout."""
    path = os.environ.get("FIRNC") or os.path.join(ROOT, "compiler/target/release/firnc")
    if not os.access(path, os.X_OK):
        raise SystemExit("no compiler at %s -- run: cargo build --release --manifest-path compiler/Cargo.toml" % path)
    return path
