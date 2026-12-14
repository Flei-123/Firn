#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/wasm/test_threads.sh -- Compiler, binary, validation, and runtime
# verification for WebAssembly threads, 0xFE atomics, and shared memory.
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
export FIRNLIB="$ROOT/lib"
FIRNC="${FIRNC:-$ROOT/compiler/target/release/firnc}"
D=$(mktemp -d "${TMPDIR:-/tmp}/firn-wasm-threads.XXXXXX")
trap 'rm -rf "$D"' EXIT

fail=0
pass=0
ok() { pass=$((pass + 1)); echo "  OK   $1"; }
bad() { fail=$((fail + 1)); echo "  FAIL $1"; }

echo "== 1. Explicit --wasm-threads + --wasm-max-memory=256 on atomic program =="
cat > "$D/atomic_probe.fi" <<'EOF'
fn main() -> i32 {
    var x: u64 = 10
    let old1: u64 = __atomic_add(&x, 5)
    if old1 != 10 || x != 15 { return 1 }
    let old2: u64 = __atomic_swap(&x, 15, 42)
    if old2 != 15 || x != 42 { return 2 }
    let old3: u64 = __atomic_swap(&x, 99, 100)
    if old3 != 42 || x != 42 { return 3 }
    return 0
}
EOF

"$FIRNC" --no-cache --opt-level=dev-fast --target=wasm32-browser --wasm-threads --wasm-max-memory=256 \
    -o "$D/probe.thr.wasm" "$D/atomic_probe.fi"
"$FIRNC" --no-cache --opt-level=dev-fast --target=wasm32-browser --wasm-threads --wasm-max-memory=256 \
    --emit=asm -o "$D/probe.thr.wat" "$D/atomic_probe.fi"

if wasm-validate --enable-threads "$D/probe.thr.wasm"; then ok "probe.thr.wasm validates (--enable-threads)"; else bad "probe.thr.wasm validate"; fi
if wat2wasm --enable-threads "$D/probe.thr.wat" -o "$D/probe.thr.w2w.wasm" \
    && cp "$D/probe.thr.wasm" "$D/probe.thr.strip.wasm" \
    && wasm-strip "$D/probe.thr.strip.wasm" \
    && cmp -s "$D/probe.thr.strip.wasm" "$D/probe.thr.w2w.wasm"; then
    ok "probe.thr.wat -> wat2wasm matches binary octet-for-octet"
else
    bad "probe.thr.wat -> wat2wasm mismatch"
fi

hdr=$(wasm-objdump -x "$D/probe.thr.wasm")
dis=$(wasm-objdump -d "$D/probe.thr.wasm")
for pat in "max=4096 shared <- env.memory" "DataCount:" "passive" "name: \"firn.memory\""; do
    if printf '%s\n' "$hdr" | grep -q "$pat"; then ok "header contains '$pat'"; else bad "header missing '$pat'"; fi
done
for pat in "fe 1f 03 00" "fe 49 03 00" "fe 03 00" "fe 00 02 00" "fe 01 02 00" "fe 10 02 00" "fe 17 02 00" "fe 48 02 00" "memory.init"; do
    if printf '%s\n' "$dis" | grep -q "$pat"; then ok "disasm contains '$pat'"; else bad "disasm missing '$pat'"; fi
done
if node "$ROOT/tools/wasm/run.mjs" "$D/probe.thr.wasm"; then ok "probe.thr.wasm runs under node (exit 0)"; else bad "probe.thr.wasm run failed"; fi

echo "== 2. Default single-threaded build keeps unshared memory & no 0xFE =="
"$FIRNC" --no-cache --opt-level=dev-fast --target=wasm32-browser -o "$D/probe.st.wasm" "$D/atomic_probe.fi"
"$FIRNC" --no-cache --opt-level=dev-fast --target=wasm32-browser --emit=asm -o "$D/probe.st.wat" "$D/atomic_probe.fi"
if wasm-validate "$D/probe.st.wasm"; then ok "probe.st.wasm validates without --enable-threads"; else bad "probe.st.wasm validate"; fi
if wat2wasm "$D/probe.st.wat" -o "$D/probe.st.w2w.wasm" \
    && cp "$D/probe.st.wasm" "$D/probe.st.strip.wasm" \
    && wasm-strip "$D/probe.st.strip.wasm" \
    && cmp -s "$D/probe.st.strip.wasm" "$D/probe.st.w2w.wasm"; then
    ok "probe.st.wat -> plain wat2wasm matches binary octet-for-octet"
else
    bad "probe.st.wat -> plain wat2wasm mismatch"
fi
if node "$ROOT/tools/wasm/run.mjs" "$D/probe.st.wasm"; then ok "probe.st.wasm runs under node (exit 0)"; else bad "probe.st.wasm run failed"; fi

echo "== 3. --wasm-threads=off refuses thread programs =="
if "$FIRNC" --no-cache --target=wasm32-browser --wasm-threads=off -o "$D/refused.wasm" "$ROOT/tests/860_thread_basic.fi" 2>"$D/refused.err"; then
    bad "--wasm-threads=off should have refused 860_thread_basic"
else
    ok "--wasm-threads=off refuses 860_thread_basic"
fi

echo "== 4. Multi-threaded Firn tests (auto-detected, dev-fast + release-fast) =="
for t in 834_arc_thread 860_thread_basic 861_thread_gc 862_thread_local; do
    for lvl in dev-fast release-fast; do
        "$FIRNC" --no-cache --opt-level="$lvl" --target=wasm32-browser -o "$D/$t.$lvl.wasm" "$ROOT/tests/$t.fi"
        if wasm-validate --enable-threads "$D/$t.$lvl.wasm"; then
            ok "$t ($lvl) wasm-validate"
        else
            bad "$t ($lvl) wasm-validate"
        fi
        if timeout 30 node --stack-size=7800 "$ROOT/tools/wasm/run.mjs" "$D/$t.$lvl.wasm"; then
            ok "$t ($lvl) node run.mjs exit 0"
        else
            bad "$t ($lvl) node run.mjs failed"
        fi
    done
    "$FIRNC" --no-cache --opt-level=dev-fast --target=wasm32-browser --emit=asm -o "$D/$t.wat" "$ROOT/tests/$t.fi"
    if wat2wasm --enable-threads "$D/$t.wat" -o "$D/$t.w2w.wasm" \
        && cp "$D/$t.dev-fast.wasm" "$D/$t.strip.wasm" \
        && wasm-strip "$D/$t.strip.wasm" \
        && cmp -s "$D/$t.strip.wasm" "$D/$t.w2w.wasm"; then
        ok "$t wat2wasm --enable-threads octet-for-octet"
    else
        bad "$t wat2wasm mismatch"
    fi
done

echo "== 5. Browser Web Worker + SharedArrayBuffer (headless Chromium, COOP/COEP) =="
if command -v chromium >/dev/null && python3 -c "import websocket" 2>/dev/null; then
    mkdir -p "$D/web"
    cat > "$D/web/browser_thr.fi" <<'EOF'
import plat.web

static mut G_SUM: u64 = 0
static mut G_DONE: u64 = 0

fn __thread_work(kind: u64, arg: u64) -> u64 {
    let _k: u64 = kind
    let _a: u64 = arg
    var i: u64 = 0
    while i < 5000 {
        let _old: u64 = __atomic_add(&G_SUM, 1)
        i = i + 1
    }
    let _d: u64 = __atomic_add(&G_DONE, 1)
    return 77
}

fn main() -> i32 {
    if !thread_init() { return 10 }
    let h1: u64 = thread_start(1, 0)
    let h2: u64 = thread_start(2, 0)
    if h1 == 0 || h2 == 0 { return 11 }
    let _d1: bool = thread_detach(h1)
    let _d2: bool = thread_detach(h2)
    return 0
}

#[export_c]
fn firn_probe_status() -> u32 {
    if __atomic_add(&G_DONE, 0) < 2 as u64 { return 0 as u32 }
    return __atomic_add(&G_SUM, 0) as u32
}
EOF
    "$FIRNC" --no-cache --opt-level=release-safe --target=wasm32-browser -o "$D/web/browser_thr.wasm" "$D/web/browser_thr.fi"
    cp "$ROOT/demos/webdemo/firn.js" "$D/web/firn.js"
    cp "$ROOT/demos/webdemo/DejaVuSans.ttf" "$D/web/DejaVuSans.ttf"
    cat > "$D/web/index.html" <<'EOF'
<!doctype html>
<html><body>
<canvas id="firn"></canvas>
<script src="firn.js" data-wasm="browser_thr.wasm" data-font="DejaVuSans.ttf"></script>
</body></html>
EOF
    if python3 - "$D/web" <<'PY'
import http.server, socketserver, threading, subprocess, socket, time, json, sys, urllib.request
import websocket

root = sys.argv[1]
class Handler(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *a, **kw): super().__init__(*a, directory=root, **kw)
    def end_headers(self):
        self.send_header("Cross-Origin-Opener-Policy", "same-origin")
        self.send_header("Cross-Origin-Embedder-Policy", "require-corp")
        super().end_headers()
    def guess_type(self, path):
        return "application/wasm" if path.endswith(".wasm") else super().guess_type(path)
    def log_message(self, *a): pass

httpd = socketserver.TCPServer(("127.0.0.1", 0), Handler)
port = httpd.server_address[1]
threading.Thread(target=httpd.serve_forever, daemon=True).start()
s = socket.socket(); s.bind(("127.0.0.1", 0)); cdp_port = s.getsockname()[1]; s.close()
proc = subprocess.Popen([
    "chromium", "--headless=new", "--no-sandbox", "--disable-gpu",
    "--remote-allow-origins=*", f"--remote-debugging-port={cdp_port}", "about:blank"
], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
try:
    ws_url = None
    for _ in range(50):
        try:
            tabs = json.loads(urllib.request.urlopen(f"http://127.0.0.1:{cdp_port}/json/list").read())
            if tabs: ws_url = tabs[0]["webSocketDebuggerUrl"]; break
        except Exception: time.sleep(0.1)
    assert ws_url
    ws = websocket.create_connection(ws_url, timeout=15)
    seq = [0]
    def cdp(method, params=None):
        seq[0] += 1
        ws.send(json.dumps({"id": seq[0], "method": method, "params": params or {}}))
        while True:
            msg = json.loads(ws.recv())
            if msg.get("id") == seq[0]: return msg
    cdp("Page.enable")
    cdp("Page.navigate", {"url": f"http://127.0.0.1:{port}/index.html"})
    res = None
    for _ in range(80):
        r = cdp("Runtime.evaluate", {
            "expression": "JSON.stringify({iso: self.crossOriginIsolated, err: document.body.dataset.error || '', sum: window.firnExports && window.firnExports.firn_probe_status ? window.firnExports.firn_probe_status() : -1})",
            "returnByValue": True
        })
        val = r.get("result", {}).get("result", {}).get("value")
        if val:
            res = json.loads(val)
            if res["sum"] == 10000 or res["err"]: break
        time.sleep(0.1)
    assert res and res["iso"] and res["err"] == "" and res["sum"] == 10000, f"failed: {res}"
finally:
    proc.terminate()
    try: proc.wait(timeout=3)
    except Exception: proc.kill()
    httpd.shutdown()
PY
    then
        ok "Chromium Web Worker + SharedArrayBuffer + 0xFE atomics (sum=10000)"
    else
        bad "Chromium Web Worker + SharedArrayBuffer test"
    fi
else
    echo "  SKIP chromium/websocket not installed"
fi

echo "== Summary: $pass passed, $fail failed =="
[ "$fail" -eq 0 ]
