#!/usr/bin/env python3
"""`firn mcp`, `firn explain`, `firn guide` and `firn fix` through the built driver.

usage: driver_test.py FIRN FIRNC
"""
import json
import os
import pathlib
import subprocess
import sys
import tempfile
import time

ROOT = pathlib.Path(__file__).resolve().parents[2]
BROKEN = 'struct C { value: i32 }\nfn main() -> i32 {\n    let n: i32 = 0\n    let c: C = C { value: 0 }\n    n += c.valu\n    return n\n}\n'
# A lexer error hides the type errors, so `fix` needs a second round for this one.
PASTED = BROKEN.replace("    return n\n", "    let s: str = “x”\n    return n\n")
HELLO = 'import std.io\nfn main() -> i32 {\n    io.print_line("hello")\n    return 3\n}\n'
ENDLESS = 'fn main() -> i32 {\n    var n: u64 = 0\n    while true { n = n +% 1 }\n    return 0\n}\n'

failures = []


def check(name, condition, detail=""):
    print("  %-4s %s" % ("ok" if condition else "FAIL", name))
    if not condition:
        failures.append(name)
        print("       " + str(detail)[:400])


class Client:
    def __init__(self, firn, env):
        self.server = subprocess.Popen([firn, "mcp"], stdin=subprocess.PIPE,
                                       stdout=subprocess.PIPE, text=True, env=env)
        self.next_id = 0

    def send(self, line):
        self.server.stdin.write(line + "\n")
        self.server.stdin.flush()

    def ask(self, method, params=None):
        self.next_id += 1
        self.send(json.dumps({"jsonrpc": "2.0", "id": self.next_id, "method": method,
                              "params": params or {}}))
        answer = json.loads(self.server.stdout.readline())
        check("%s answers its own id" % method, answer.get("id") == self.next_id, answer)
        return answer

    def tool(self, name, **arguments):
        result = self.ask("tools/call", {"name": name, "arguments": arguments})["result"]
        return result["content"][0]["text"], result["isError"]


def test_protocol(client):
    hello = client.ask("initialize", {"protocolVersion": "2024-11-05"})["result"]
    check("initialize names the server and its tools",
          hello["serverInfo"]["name"] == "firn" and "tools" in hello["capabilities"], hello)
    client.send('{"jsonrpc":"2.0","method":"notifications/initialized"}')
    tools = client.ask("tools/list")["result"]["tools"]
    check("the tools", [t["name"] for t in tools] == ["check", "run", "explain", "doc", "guide"], tools)
    check("unknown method is refused", client.ask("nope")["error"]["code"] == -32601)
    client.send("this is not json")
    check("parse error", json.loads(client.server.stdout.readline())["error"]["code"] == -32700)


def test_tools(client):
    text, failed = client.tool("check", code=BROKEN)
    codes = [json.loads(line)["code"] for line in text.splitlines()]
    check("check answers coded diagnostics", not failed and "F0496" in codes and "F0307" in codes, text)
    check("check of a good program", client.tool("check", code=HELLO)[0].startswith("ok"))
    text, failed = client.tool("run", code=HELLO)
    check("run answers exit code and output",
          not failed and "exit code: 3" in text and "stdout:\nhello" in text, text)
    text, failed = client.tool("run", code=BROKEN)
    check("run of a broken program", failed and "F0307" in text, text)
    started = time.time()
    text, failed = client.tool("run", code=ENDLESS, timeout_seconds=2)
    check("run stops at the time limit", failed and "time limit of 2 s" in text and time.time() - started < 90, text)
    text, failed = client.tool("explain", code="F0301")
    check("explain", not failed and "## Wrong" in text, text)
    text, failed = client.tool("doc", module="std.pystr")
    check("doc lists exported functions", not failed and "fn rfind" in text, text)
    check("doc stays inside the library", client.tool("doc", module="../secret")[1])
    text, failed = client.tool("guide")
    check("guide lists the sections", not failed and "6.2  Enums and match" in text, text)
    text, failed = client.tool("guide", topic="6.2")
    check("guide prints one section", not failed and text.startswith("### 6.2 ") and "### 6.3" not in text, text)
    check("guide knows no such topic", client.tool("guide", topic="zzqqy")[1])


def test_commands(firn, env, scratch):
    source = pathlib.Path(scratch, "broken.fi")
    source.write_text(PASTED)
    preview = subprocess.run([firn, "fix", "--dry-run", str(source)], capture_output=True, text=True, env=env)
    check("fix --dry-run shows the first round and leaves the file",
          source.read_text() == PASTED and 'let s: str = "x"' in preview.stdout, preview)
    run = subprocess.run([firn, "fix", str(source)], capture_output=True, text=True, env=env)
    fixed = source.read_text()
    check("fix repairs the file", run.returncode == 0 and "var n" in fixed and "c.value" in fixed, run)
    page = subprocess.run([firn, "explain", "F0301"], capture_output=True, text=True, env=env)
    check("explain prints the page", page.returncode == 0 and page.stdout.startswith("# F0301"), page)


def guide(firn, env, *topic):
    return subprocess.run([firn, "guide", *topic], capture_output=True, text=True, env=env)


def test_guide(firn, env):
    closures = guide(firn, env, "Closures").stdout
    check("guide finds a section by a word and prints its subsections once",
          closures.startswith("## 5. ") and closures.count("### 5.1 ") == 1 and "## 6." not in closures, closures)
    hits = guide(firn, env, "opt_some").stdout
    check("guide falls back to the text", "9.3  Option" in hits and "\n    " in hits, hits)
    unknown = guide(firn, env, "zzqqy")
    check("guide refuses an unknown topic", unknown.returncode == 1 and "zzqqy" in unknown.stderr, unknown)


def main():
    firn, firnc = (str(pathlib.Path(a).resolve()) for a in sys.argv[1:3])
    env = dict(os.environ, FIRNC=firnc, FIRNLIB=str(ROOT / "lib"))
    client = Client(firn, env)
    try:
        test_protocol(client)
        test_tools(client)
        client.server.stdin.close()
        check("server ends with its input", client.server.wait(timeout=30) == 0)
    finally:
        client.server.kill()
    with tempfile.TemporaryDirectory() as scratch:
        test_commands(firn, env, scratch)
    test_guide(firn, env)
    print("driver: %d failure(s)" % len(failures))
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
