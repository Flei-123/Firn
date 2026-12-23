#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
# tools/wasm/threadcheck.py -- two Web Worker threads on shared memory in a real browser
# (called by tools/wasm/test_threads.sh with the directory that holds its probe page).
#
# Usage: threadcheck.py <dir with index.html, firn.js, browser_thr.wasm>
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))  # also under python3 -I
from cdp import Browser, StaticServer  # noqa: E402

# what the two threads of the probe program add up to
EXPECTED_SUM = 10000
STATE = ("JSON.stringify({iso: self.crossOriginIsolated, err: document.body.dataset.error || '',"
         " sum: window.firnExports && window.firnExports.firn_probe_status"
         " ? window.firnExports.firn_probe_status() : -1})")


def main():
    server = StaticServer(os.path.abspath(sys.argv[1]), isolated=True)
    browser = Browser()
    state = {}

    def finished():
        state.update(json.loads(browser.js(STATE) or "{}"))
        return state.get("sum") == EXPECTED_SUM or bool(state.get("err"))

    try:
        browser.navigate(server.url("index.html"))
        browser.wait_until(finished, seconds=10.0)
    finally:
        browser.close()
        server.close()
    if not (state.get("iso") and state.get("err") == "" and state.get("sum") == EXPECTED_SUM):
        sys.exit("threadcheck: failed: %s" % state)


main()
