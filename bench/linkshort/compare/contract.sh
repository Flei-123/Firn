#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# contract.sh <name>...: runs INSIDE the container. blood-bench's 46 checks
# (test.mjs, with kill -9 in the middle of the writes) against each server.
set -uo pipefail
cd /out/work/api
cp /bin-under-test/api-firn /out/api-blood /out/api-rattle /out/api-rust . 2> /dev/null
cp /out/api-blood4 . 2> /dev/null
sed -i 's/^export const LANGS = { /export const LANGS = { firn: [".\/api-firn"], /' lib.mjs
# Every commit of the Firn API is synced to disk: on a busy machine its 3000
# counted redirects alone can take many minutes.
limit=${CONTRACT_TIMEOUT:-1800}
rc=0
port=9300
for name in "$@"; do
    [ -x "api-$name" ] || continue
    port=$((port + 1))
    started=$SECONDS
    timeout "$limit" node test.mjs "$name" "$port" > "/tmp/contract-$name.log" 2>&1
    status=$?
    tail -4 "/tmp/contract-$name.log"
    echo "$name: exit $status after $((SECONDS - started)) s"
    [ "$status" -eq 0 ] || rc=1
done
exit $rc
