#!/usr/bin/env python3
"""LSP cross-check of the editor features: completion after `value.`,
signature help, symbols and code actions.

Usage:  editor_features.py <path-to-firnc>
"""
import os
import sys
import tempfile

import client

SOURCE = """struct Point {
    x: i64,
    y: i64,
}

impl Point {
    fn shifted(self, dx: i64) -> i64 {
        return self.x + dx
    }
}

fn add(left: i64, right: i64) -> i64 {
    return left + right
}

fn main() {
    var numbers = Vec[i64].new()
    let name: str = "firn"
    let point = Point { x: 1, y: 2 }
    numbers.push(add(point.x, point.y))
    println(f"{name}")
}
"""


def check(condition, what, got=None):
    if condition:
        client.ok(what)
    else:
        client.bad(what, got)


def position(uri, needle, offset):
    line, column = client.find(SOURCE, needle)
    return {"textDocument": {"uri": uri},
            "position": {"line": line, "character": column + offset}}


def completion_labels(server, uri, needle, offset):
    reply = server.request("textDocument/completion", position(uri, needle, offset))
    return [item["label"] for item in (reply.get("result") or {}).get("items", [])]


def check_completion(server, uri):
    for receiver, needle, wanted in (
            ("Vec", "numbers.push", {"push", "len"}),
            ("struct", "point.x", {"x", "y", "shifted"})):
        labels = completion_labels(server, uri, needle, needle.index(".") + 1)
        check(wanted <= set(labels), f"completion after a {receiver} value", labels[:30])
    typed = SOURCE.replace('println(f"{name}")', "name.")
    server.notify("textDocument/didChange", {
        "textDocument": {"uri": uri, "version": 2},
        "contentChanges": [{"text": typed}]})
    line, column = client.find(typed, "    name.")
    reply = server.request("textDocument/completion", {
        "textDocument": {"uri": uri},
        "position": {"line": line, "character": column + len("    name.")}})
    labels = [item["label"] for item in (reply.get("result") or {}).get("items", [])]
    check("len" in labels, "completion on a half-typed str line", labels[:30])
    server.notify("textDocument/didChange", {
        "textDocument": {"uri": uri, "version": 3},
        "contentChanges": [{"text": SOURCE}]})


def check_signature_help(server, uri):
    needle = "add(point.x, "
    reply = server.request("textDocument/signatureHelp", position(uri, needle, len(needle)))
    result = reply.get("result") or {}
    signatures = result.get("signatures") or []
    check(bool(signatures) and "left: i64" in signatures[0]["label"]
          and result.get("activeParameter") == 1,
          "signature help marks the second parameter", result)


def check_symbols(server, uri):
    reply = server.request("textDocument/documentSymbol", {"textDocument": {"uri": uri}})
    names = [symbol["name"] for symbol in reply.get("result") or []]
    check({"Point", "add", "main"} <= set(names), "document symbols", names)
    reply = server.request("workspace/symbol", {"query": "add"})
    names = [symbol["name"] for symbol in reply.get("result") or []]
    check("add" in names, "workspace symbols", names)


def check_code_action(server, uri):
    misspelled = SOURCE.replace('println(f"{name}")', 'println(f"{nme}")')
    server.notify("textDocument/didChange", {
        "textDocument": {"uri": uri, "version": 4},
        "contentChanges": [{"text": misspelled}]})
    diagnostics = server.wait_for("textDocument/publishDiagnostics")["params"]["diagnostics"]
    while diagnostics == []:
        diagnostics = server.wait_for("textDocument/publishDiagnostics")["params"]["diagnostics"]
    reply = server.request("textDocument/codeAction", {
        "textDocument": {"uri": uri}, "range": diagnostics[0]["range"],
        "context": {"diagnostics": diagnostics}})
    edits = [edit["newText"]
             for action in reply.get("result") or []
             for changes in action["edit"]["changes"].values()
             for edit in changes]
    check("name" in edits, "code action applies the did-you-mean suggestion",
          {"diagnostics": diagnostics, "actions": reply.get("result")})


DEPENDENCY_FILES = {
    "geo/firn.package": "package  geo\nversion  0.1.0\nsource   src\n",
    "geo/src/geo.fi": "fn double(x: i64) -> i64 {\n    return x * 2\n}\n",
    "app/firn.package": ("package  app\nversion  0.1.0\nstart    src/main.fi\nsource   src\n"
                         "needs    geo ../geo 0.1.0\n"),
    "app/src/main.fi": 'import geo\n\nfn main() {\n    let twice = geo.double(21)\n    println(f"{twice}")\n}\n',
}


def check_dependency_definition(server, root):
    for name, text in DEPENDENCY_FILES.items():
        path = os.path.join(root, name)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8") as handle:
            handle.write(text)
    source = DEPENDENCY_FILES["app/src/main.fi"]
    uri = "file://" + os.path.join(root, "app/src/main.fi")
    server.notify("textDocument/didOpen", {"textDocument": {
        "uri": uri, "languageId": "firn", "version": 1, "text": source}})
    line, column = client.find(source, "double")
    reply = server.request("textDocument/definition", {
        "textDocument": {"uri": uri}, "position": {"line": line, "character": column + 1}})
    found = str(reply.get("result"))
    check("geo/src/geo.fi" in found, "definition jumps into a package dependency", found)


def main():
    with tempfile.TemporaryDirectory() as root:
        path = os.path.join(root, "main.fi")
        with open(path, "w", encoding="utf-8") as handle:
            handle.write(SOURCE)
        uri = "file://" + path
        server = client.Server(sys.argv[1])
        server.request("initialize", {"processId": os.getpid(),
                                      "rootUri": "file://" + root, "capabilities": {}})
        server.notify("initialized", {})
        server.notify("textDocument/didOpen", {"textDocument": {
            "uri": uri, "languageId": "firn", "version": 1, "text": SOURCE}})
        diagnostics = server.wait_for("textDocument/publishDiagnostics")["params"]["diagnostics"]
        check(diagnostics == [], "the test program compiles", diagnostics)
        check_completion(server, uri)
        check_signature_help(server, uri)
        check_symbols(server, uri)
        check_code_action(server, uri)
        check_dependency_definition(server, root)
        server.close()
    print(f"\nLSP editor features: {client.PASS} passed, {client.FAIL} failed")
    return 1 if client.FAIL else 0


if __name__ == "__main__":
    sys.exit(main())
