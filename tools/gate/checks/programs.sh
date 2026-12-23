#!/usr/bin/env bash
# Every negative and positive test program through stage 0 (tools/testcases/run_many.sh).
set -uo pipefail
cd "$(dirname "$0")/../../.."
ls tests/neg/*.fi tests/*.fi tests/opt/*.fi examples/*.fi | bash tools/testcases/run_many.sh
