#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
# tools/http/hold_check.py -- held replies, the round-end callback and worker
# threads of lib/http/server.fi. While the gate file exists the callback does
# not return, so nothing held may arrive.
#
#   python3 tools/http/hold_check.py <hold_main binary> <workdir>
import base64, os, random, socket, struct, subprocess, sys, time

BIN, WORK = sys.argv[1], sys.argv[2]
os.makedirs(WORK, exist_ok=True)
GATE = os.path.join(WORK, "gate")
FAILED_BODY = b"the round-end hook failed\n"
ok = total = 0
port = 21000 + random.randrange(0, 800)


def check(name, cond, detail=""):
    global ok, total
    total += 1
    if cond:
        ok += 1
    else:
        print("  FAIL", name, str(detail)[:300])


class Server:
    def __init__(self, threads=1):
        global port
        port += 1
        self.port = port
        open_gate()
        self.p = subprocess.Popen([BIN, str(port), GATE, str(threads)])
        for _ in range(200):
            try:
                socket.create_connection(("127.0.0.1", port), 1).close()
                return
            except OSError:
                time.sleep(0.05)
        raise SystemExit("hold server did not start")

    def stop(self):
        open_gate()
        self.p.kill()
        self.p.wait()


def open_gate():
    if os.path.exists(GATE):
        os.remove(GATE)


def close_gate():
    open(GATE, "w").close()


def get(path, extra=""):
    return ("GET %s HTTP/1.1\r\nHost: a\r\n%s\r\n" % (path, extra)).encode()


def connect(p):
    return socket.create_connection(("127.0.0.1", p), 5)


# What arrives until `want` complete responses are in, the peer closes, or
# `quiet` seconds pass without an octet.
def drain(s, want=0, quiet=0.3):
    out = b""
    s.settimeout(quiet)
    try:
        while want == 0 or len(responses(out)) < want:
            b = s.recv(65536)
            if not b:
                break
            out += b
    except (socket.timeout, ConnectionResetError):
        pass
    return out


def responses(data):
    out = []
    while data:
        head, sep, rest = data.partition(b"\r\n\r\n")
        if not sep:
            break
        lines = head.split(b"\r\n")
        status = int(lines[0].split()[1])
        length = 0
        for line in lines[1:]:
            name, _, value = line.partition(b":")
            if name.lower() == b"content-length":
                length = int(value)
        if len(rest) < length:
            break
        out.append((status, rest[:length]))
        data = rest[length:]
    return out


def one(p, path):
    s = connect(p)
    s.sendall(get(path))
    r = responses(drain(s, 1, 3.0))
    s.close()
    return r[0] if r else (0, b"")


def stats(p):
    body = one(p, "/stats")[1].decode()
    return dict((k, int(v)) for k, v in (part.split("=") for part in body.split()))


def held_reply_waits(p):
    close_gate()
    s = connect(p)
    s.sendall(get("/hold?id=a"))
    early = drain(s)
    check("held reply stays back while the callback runs", early == b"", early)
    open_gate()
    r = responses(drain(s, 1, 3.0))
    check("held reply arrives after the callback", r == [(200, b"held a 0")], r)
    s.close()


def pipeline_keeps_order(p):
    close_gate()
    s = connect(p)
    s.sendall(get("/plain") + get("/hold?id=b") + get("/plain") + get("/missing"))
    early = responses(drain(s))
    check("only the reply before the held one is early", early in ([], [(200, b"plain 0")]), early)
    open_gate()
    rest = responses(drain(s, 4 - len(early), 3.0))
    check("pipelined replies keep their order", early + rest ==
          [(200, b"plain 0"), (200, b"held b 0"), (200, b"plain 0"), (404, b"not found\n")], early + rest)
    s.close()


def one_callback_for_many(p):
    before = stats(p)
    close_gate()
    first = connect(p)
    first.sendall(get("/hold?id=first"))
    time.sleep(0.2)
    rest = [connect(p) for _ in range(20)]
    for i, s in enumerate(rest):
        s.sendall(get("/hold?id=%d" % i))
    time.sleep(0.3)
    check("nothing arrives while the callback blocks", all(drain(s, 0, 0.02) == b"" for s in rest))
    open_gate()
    got = [responses(drain(s, 1, 3.0)) for s in [first] + rest]
    check("all held requests answered", all(len(r) == 1 and r[0][0] == 200 for r in got), got[:3])
    for s in [first] + rest:
        s.close()
    runs = stats(p)["runs"] - before["runs"]
    check("one callback serves the requests of a round (2 rounds)", runs == 2, runs)


def failure_turns_held_into_errors(p):
    one(p, "/fail")
    s = connect(p)
    s.sendall(get("/plain") + get("/hold?id=c") + get("/plain"))
    r = responses(drain(s, 3, 3.0))
    check("failed callback: held reply is a 500, the others are not",
          r == [(200, b"plain 0"), (500, FAILED_BODY), (200, b"plain 0")], r)
    s.sendall(get("/hold?id=d"))
    r = responses(drain(s, 1, 3.0))
    check("the connection lives on after a failed callback", r == [(200, b"held d 0")], r)
    s.close()


def head_and_close(p):
    s = connect(p)
    s.sendall(b"HEAD /hold?id=h HTTP/1.1\r\nHost: a\r\n\r\n" + get("/hold?id=e", "Connection: close\r\n"))
    data = drain(s, 0, 1.0)
    check("held HEAD has no body, held close reply closes", b"held h" not in data and data.endswith(b"held e 0")
          and s.recv(10) == b"", data)
    s.close()


def half_close_still_answers(p):
    close_gate()
    s = connect(p)
    s.sendall(get("/hold?id=f"))
    s.shutdown(socket.SHUT_WR)
    time.sleep(0.2)
    open_gate()
    r = responses(drain(s, 1, 3.0))
    check("a client that finished sending still gets its held reply", r == [(200, b"held f 0")], r)
    s.close()


def abort_in_between(p):
    before = stats(p)
    close_gate()
    s = connect(p)
    s.sendall(get("/hold?id=gone") + get("/plain"))
    time.sleep(0.2)
    s.setsockopt(socket.SOL_SOCKET, socket.SO_LINGER, struct.pack("ii", 1, 0))
    s.close()
    time.sleep(0.1)
    open_gate()
    check("the server survives a reset before the callback returned", one(p, "/plain") == (200, b"plain 0"))
    check("the callback ran for the aborted request", stats(p)["runs"] == before["runs"] + 1)
    for _ in range(30):
        a = connect(p)
        a.sendall(get("/hold?id=drop"))
        a.close()
    check("new connections in reused slots get their own replies",
          one(p, "/hold?id=mine") == (200, b"held mine 0"))


def error_after_held_stays_behind(p):
    close_gate()
    s = connect(p)
    s.sendall(get("/hold?id=g") + b"BROKEN\r\n\r\n")
    early = drain(s)
    check("a refusal does not overtake a held reply", early == b"", early)
    open_gate()
    r = responses(drain(s, 2, 3.0))
    check("held reply, then the refusal", [x[0] for x in r] == [200, 400], r)
    s.close()


def websocket_behind_held(p):
    close_gate()
    s = connect(p)
    key = base64.b64encode(os.urandom(16)).decode()
    s.sendall(get("/hold?id=w") + get("/ws", "Upgrade: websocket\r\nConnection: Upgrade\r\n"
              "Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: %s\r\n" % key))
    early = drain(s)
    check("the 101 does not overtake a held reply", early == b"", early)
    open_gate()
    data = drain(s)
    held_at, switch_at = data.find(b"held w 0"), data.find(b"101 Switching")
    check("held reply, then the upgrade", 0 < held_at < switch_at, data)
    s.sendall(b"\x81\x82\x00\x00\x00\x00hi")
    check("the WebSocket works afterwards", drain(s) == b"\x81\x02hi")
    s.close()


def held_over_h2(p):
    url = "http://127.0.0.1:%d/hold?id=h2" % p
    cmd = ["curl", "-s", "--http2-prior-knowledge", "-w", " %{http_code} %{http_version}", url]
    close_gate()
    c = subprocess.Popen(cmd, stdout=subprocess.PIPE)
    time.sleep(0.5)
    check("HTTP/2: held reply stays back", c.poll() is None)
    open_gate()
    out = c.communicate(timeout=10)[0]
    check("HTTP/2: held reply arrives", out == b"held h2 0 200 2", out)
    one(p, "/fail")
    out = subprocess.run(cmd, capture_output=True, timeout=10).stdout
    check("HTTP/2: failed callback is a 500", out == FAILED_BODY + b" 500 2", out)


def workers(threads):
    s = Server(threads)
    seen = set()
    for _ in range(80):
        status, body = one_fast(s.port, "/plain")
        seen.add(body)
    check("connections spread over the workers", len(seen) > 1, seen)
    check("every reply comes from a worker", all(b.startswith(b"plain ") for b in seen), seen)
    conns = [connect(s.port) for _ in range(40)]
    for i, c in enumerate(conns):
        c.sendall(get("/hold?id=%d" % i))
    got = [responses(drain(c, 1, 3.0)) for c in conns]
    check("held replies on several workers", all(len(r) == 1 and r[0][1].startswith(b"held %d " % i)
          for i, r in enumerate(got)), got[:3])
    for c in conns:
        c.close()
    check("stats count across workers", stats(s.port)["held"] == 40)
    one(s.port, "/stop")
    try:
        code = s.p.wait(timeout=10)
    except subprocess.TimeoutExpired:
        code = None
    check("stop ends every worker", code == 0, code)
    s.stop()


def one_fast(p, path):
    s = connect(p)
    s.sendall(get(path, "Connection: close\r\n"))
    r = responses(drain(s, 1, 3.0))
    s.close()
    return r[0] if r else (0, b"")


server = Server()
try:
    for case in (held_reply_waits, pipeline_keeps_order, one_callback_for_many, failure_turns_held_into_errors,
                 head_and_close, half_close_still_answers, abort_in_between, error_after_held_stays_behind,
                 websocket_behind_held, held_over_h2):
        began = time.time()
        case(server.port)
        if os.environ.get("HOLD_TIMES"):
            print("   %-32s %.1f s" % (case.__name__, time.time() - began), flush=True)
finally:
    server.stop()
workers(4)

print(("HOLD OK: %d / %d" if ok == total else "HOLD FAILED: %d / %d") % (ok, total))
sys.exit(0 if ok == total else 1)
