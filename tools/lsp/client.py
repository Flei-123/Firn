#!/usr/bin/env python3
"""tools/lsp/client.py — a real LSP client for the cross-check.

It talks to `firnc --lsp` over standard input and output, exactly as an
editor would: `Content-Length` header, JSON body, requests with a number,
notifications without. It checks the answers against expectations and prints
PASSED/FAILED per case at the end.

Usage:  client.py <path-to-firnc> <path-to-test-file>
"""
import json
import os
import subprocess
import sys

PASS = 0
FAIL = 0


def ok(what):
    global PASS
    PASS += 1
    print(f"  ok    {what}")


def bad(what, got=None):
    global FAIL
    FAIL += 1
    print(f"  FAIL  {what}")
    if got is not None:
        print(f"        got: {json.dumps(got)[:400]}")


class Server:
    def __init__(self, exe):
        self.p = subprocess.Popen(
            # The command line VS Code really uses.
            [exe, "--lsp", "--stdio"],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
        )
        self.id = 0

    def send(self, msg):
        body = json.dumps(msg).encode()
        self.p.stdin.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
        self.p.stdin.flush()

    def request(self, method, params):
        self.id += 1
        self.send({"jsonrpc": "2.0", "id": self.id, "method": method,
                   "params": params})
        while True:
            m = self.read()
            if m.get("id") == self.id:
                return m

    def notify(self, method, params):
        self.send({"jsonrpc": "2.0", "method": method, "params": params})

    def read(self):
        length = 0
        while True:
            line = self.p.stdout.readline()
            if not line:
                raise SystemExit("the server closed the connection")
            if line in (b"\r\n", b"\n"):
                break
            if line.lower().startswith(b"content-length:"):
                length = int(line.split(b":")[1].strip())
        return json.loads(self.p.stdout.read(length))

    def wait_for(self, method):
        for _ in range(20):
            m = self.read()
            if m.get("method") == method:
                return m
        raise SystemExit(f"no {method} arrived")

    def close(self):
        self.request("shutdown", {})
        self.notify("exit", {})
        self.p.wait(timeout=10)


def find(text, needle):
    for i, ln in enumerate(text.split("\n")):
        c = ln.find(needle)
        if c >= 0:
            return i, c
    raise SystemExit(f"'{needle}' not found in the test file")


def main():
    exe, path = sys.argv[1], sys.argv[2]
    uri = "file://" + os.path.abspath(path)
    src = open(path, encoding="utf-8").read()
    s = Server(exe)

    # --- 1. initialize -----------------------------------------------------
    r = s.request("initialize", {"processId": os.getpid(), "rootUri": None,
                                 "capabilities": {}})
    caps = r.get("result", {}).get("capabilities", {})
    for want in ("definitionProvider", "renameProvider", "hoverProvider",
                 "completionProvider", "documentFormattingProvider"):
        if caps.get(want):
            ok(f"initialize announces {want}")
        else:
            bad(f"initialize announces {want}", caps)
    s.notify("initialized", {})

    # --- 2. didOpen -> diagnostics ----------------------------------------
    s.notify("textDocument/didOpen", {"textDocument": {
        "uri": uri, "languageId": "firn", "version": 1, "text": src}})
    d = s.wait_for("textDocument/publishDiagnostics")
    diags = d["params"]["diagnostics"]
    if diags == []:
        ok("the sound file has no diagnostics")
    else:
        bad("the sound file has no diagnostics", diags)

    # --- 3. definition ----------------------------------------------------
    l, c = find(src, "total(2)")
    r = s.request("textDocument/definition", {
        "textDocument": {"uri": uri}, "position": {"line": l, "character": c}})
    res = r.get("result")
    if res and res.get("range", {}).get("start", {}).get("line") == \
            find(src, "fn total(")[0]:
        ok("definition of the function `total`")
    else:
        bad("definition of the function `total`", res)

    # a LOCAL variable: `count` inside `total`
    l, c = find(src, "return count")
    r = s.request("textDocument/definition", {
        "textDocument": {"uri": uri},
        "position": {"line": l, "character": c + len("return ")}})
    res = r.get("result")
    if res and res.get("range", {}).get("start", {}).get("line") == \
            find(src, "var count")[0]:
        ok("definition of the local variable `count`")
    else:
        bad("definition of the local variable `count`", res)

    # --- 4. hover ---------------------------------------------------------
    l, c = find(src, "total(2)")
    r = s.request("textDocument/hover", {
        "textDocument": {"uri": uri}, "position": {"line": l, "character": c}})
    val = (r.get("result") or {}).get("contents", {}).get("value", "")
    if "function" in val and "total" in val:
        ok("hover names the function")
    else:
        bad("hover names the function", r.get("result"))

    # --- 5. completion ----------------------------------------------------
    l, c = find(src, "return count")
    r = s.request("textDocument/completion", {
        "textDocument": {"uri": uri}, "position": {"line": l, "character": c}})
    labels = [i["label"] for i in (r.get("result") or {}).get("items", [])]
    for want in ("total", "count", "Point", "LIMIT", "while"):
        if want in labels:
            ok(f"completion offers `{want}`")
        else:
            bad(f"completion offers `{want}`", labels[:30])
    if "other_only" not in labels:
        ok("completion does not offer a foreign local")
    else:
        bad("completion does not offer a foreign local", labels[:30])

    # --- 6. rename --------------------------------------------------------
    l, c = find(src, "var count")
    r = s.request("textDocument/rename", {
        "textDocument": {"uri": uri},
        "position": {"line": l, "character": c + len("var ")},
        "newName": "tally"})
    edits = (r.get("result") or {}).get("changes", {}).get(uri, [])
    # `count` stands four times inside `total`: declaration, twice in
    # `count = count + k`, and in `return count`.
    if len(edits) == 4:
        ok("rename changes exactly the four places of the local")
    else:
        bad("rename changes exactly the four places of the local", edits)
    field_line = find(src, "count: i32")[0]
    if all(e["range"]["start"]["line"] != field_line for e in edits):
        ok("rename leaves the struct field alone")
    else:
        bad("rename leaves the struct field alone", edits)

    l, c = find(src, "fn total(")
    r = s.request("textDocument/rename", {
        "textDocument": {"uri": uri},
        "position": {"line": l, "character": c + len("fn ")},
        "newName": "amount"})
    edits = (r.get("result") or {}).get("changes", {}).get(uri, [])
    if len(edits) == 2:
        ok("rename of the function hits declaration and call")
    else:
        bad("rename of the function hits declaration and call", edits)

    # --- 7. a broken file gives diagnostics WITH a suggestion -------------
    broken = src.replace("return count", "return cout")
    s.notify("textDocument/didChange", {
        "textDocument": {"uri": uri, "version": 2},
        "contentChanges": [{"text": broken}]})
    d = s.wait_for("textDocument/publishDiagnostics")
    diags = d["params"]["diagnostics"]
    if len(diags) >= 1 and "unknown name 'cout'" in diags[0]["message"]:
        ok("the broken file reports the unknown name")
    else:
        bad("the broken file reports the unknown name", diags)
    if diags and "help: did you mean 'count'?" in diags[0]["message"]:
        ok("the diagnostic carries the suggestion")
    else:
        bad("the diagnostic carries the suggestion", diags)
    if diags and diags[0]["range"]["start"]["line"] == find(broken, "return cout")[0]:
        ok("the diagnostic sits on the right line")
    else:
        bad("the diagnostic sits on the right line", diags)

    s.notify("textDocument/didChange", {
        "textDocument": {"uri": uri, "version": 3},
        "contentChanges": [{"text": src}]})
    d = s.wait_for("textDocument/publishDiagnostics")
    if d["params"]["diagnostics"] == []:
        ok("after the correction the diagnostics are gone")
    else:
        bad("after the correction the diagnostics are gone",
            d["params"]["diagnostics"])

    # --- 8. counter-checks -------------------------------------------------
    r = s.request("textDocument/definition", {
        "textDocument": {"uri": uri}, "position": {"line": 0, "character": 0}})
    if r.get("result") in (None, [], {}):
        ok("no definition in the void")
    else:
        bad("no definition in the void", r.get("result"))
    r = s.request("textDocument/thisDoesNotExist", {})
    if "id" in r:
        ok("an unknown request is answered")
    else:
        bad("an unknown request is answered", r)

    # --- 9. formatting ----------------------------------------------------
    ugly = "fn main( ) -> i32 {\n  return    1\n}\n"
    s.notify("textDocument/didChange", {
        "textDocument": {"uri": uri, "version": 4},
        "contentChanges": [{"text": ugly}]})
    s.wait_for("textDocument/publishDiagnostics")
    r = s.request("textDocument/formatting", {
        "textDocument": {"uri": uri},
        "options": {"tabSize": 4, "insertSpaces": True}})
    edits = r.get("result") or []
    if edits and edits[0]["newText"] == "fn main() -> i32 {\n    return 1\n}\n":
        ok("formatting delivers the shape of firnfmt")
    else:
        bad("formatting delivers the shape of firnfmt", edits)

    # --- 10. imports and the prelude --------------------------------------
    mpath = os.path.join(os.path.dirname(os.path.abspath(path)), "sample_modules.fi")
    muri = "file://" + mpath
    msrc = open(mpath, encoding="utf-8").read()
    s.notify("textDocument/didOpen", {"textDocument": {
        "uri": muri, "languageId": "firn", "version": 1, "text": msrc}})
    d = s.wait_for("textDocument/publishDiagnostics")
    if d["params"]["diagnostics"] == []:
        ok("imports and the prelude raise no false errors")
    else:
        bad("imports and the prelude raise no false errors",
            d["params"]["diagnostics"])

    wrong = msrc.replace('io.print_line("hello")', 'io.print_lines("hello")')
    s.notify("textDocument/didChange", {
        "textDocument": {"uri": muri, "version": 2},
        "contentChanges": [{"text": wrong}]})
    d = s.wait_for("textDocument/publishDiagnostics")
    diags = d["params"]["diagnostics"]
    if diags and "print_lines" in diags[0]["message"] and \
            diags[0]["range"]["start"]["line"] == find(wrong, "print_lines")[0]:
        ok("a wrong module member is reported on its line")
    else:
        bad("a wrong module member is reported on its line", diags)
    s.notify("textDocument/didChange", {
        "textDocument": {"uri": muri, "version": 3},
        "contentChanges": [{"text": msrc}]})
    s.wait_for("textDocument/publishDiagnostics")

    l, c = find(msrc, "io.print_line")
    r = s.request("textDocument/completion", {
        "textDocument": {"uri": muri},
        "position": {"line": l, "character": c + len("io.")}})
    labels = [i["label"] for i in (r.get("result") or {}).get("items", [])]
    if "print_line" in labels and "fn" not in labels:
        ok("completion after `io.` lists the members of std.io")
    else:
        bad("completion after `io.` lists the members of std.io", labels[:20])

    r = s.request("textDocument/completion", {
        "textDocument": {"uri": muri},
        "position": {"line": find(msrc, "println")[0], "character": 4}})
    labels = [i["label"] for i in (r.get("result") or {}).get("items", [])]
    if "println" in labels and "Vec" in labels and "fn" in labels:
        ok("plain completion offers the prelude, names and keywords")
    else:
        bad("plain completion offers the prelude, names and keywords", labels[:20])

    r = s.request("textDocument/definition", {
        "textDocument": {"uri": muri},
        "position": {"line": l, "character": c + len("io.") + 2}})
    res = r.get("result")
    if res and res.get("uri", "").endswith("/std/io.fi"):
        ok("definition of `io.print_line` jumps into std/io.fi")
    else:
        bad("definition of `io.print_line` jumps into std/io.fi", res)

    r = s.request("textDocument/hover", {
        "textDocument": {"uri": muri},
        "position": {"line": l, "character": c + len("io.") + 2}})
    res = r.get("result")
    if res and "print_line" in res["contents"]["value"]:
        ok("hover on `io.print_line` shows the signature")
    else:
        bad("hover on `io.print_line` shows the signature", res)

    s.close()
    print(f"\nLSP: {PASS} passed, {FAIL} failed")
    return 1 if FAIL else 0


if __name__ == "__main__":
    sys.exit(main())
