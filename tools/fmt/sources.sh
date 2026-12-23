#!/usr/bin/env bash
# The .fi files that have to be in canonical shape: no broken lexer cases, no
# symbolic links (bin/ points into lib/), and not tests/stable, which is frozen
# by MANIFEST.sha256 and must not be rewritten when the shape changes.
cd "$(dirname "$0")/../.."
find lib bin tests demos examples bench tools -name '*.fi' -not -type l \
    -not -path 'tests/lexneg/*' -not -path 'tests/stable/*' | sort
