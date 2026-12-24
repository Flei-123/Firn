#!/usr/bin/env bash
# Every test program says in line 1 what it expects (tools/testcases/cases.sh).
# Usage: test_headers.sh <tests/*.fi | tests/neg/*.fi> ...
set -uo pipefail
cd "$(dirname "$0")/../../.."
rc=0
for file in "$@"; do
    first=$(head -1 "$file")
    case "$file" in
        tests/neg/*) [[ $first == *expect_error:* ]] ;;
        # A #[test] file without main runs under `firnc --test` and expects nothing.
        *) [[ $first == *expect_out:* || $first == *expect_exit:* ]] ||
            { grep -q '^#\[test\]' "$file" && ! grep -q '^fn main' "$file"; } ;;
    esac || { echo "RED test_headers:$file"; rc=1; }
done
exit "$rc"
