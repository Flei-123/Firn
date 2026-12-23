const test = require("node:test");
const assert = require("node:assert");
const path = require("path");
const manifest = require("../package.json");
const { debugProgramPath, adapterScript } = require("../src/debugpaths");

test("each debug target gets its own program", () => {
  const first = debugProgramPath("/a/app", "/tmp");
  assert.notStrictEqual(first, debugProgramPath("/b/app", "/tmp"));
  assert.match(path.basename(debugProgramPath("/a/main.fi", "/tmp")), /^firn-debug-main-[0-9a-f]+$/);
});

test("the adapter is taken from the package, else from the source tree", () => {
  assert.strictEqual(adapterScript("/ext", () => true), path.join("/ext", "dap", "dap_server.py"));
  assert.match(adapterScript("/repo/editors/vscode-firn", () => false), /tools[\\/]dap[\\/]dap_server\.py$/);
});

test("F5 starts the firn debugger, not a run command", () => {
  assert.ok(manifest.contributes.debuggers.some((d) => d.type === "firn"));
  assert.ok(manifest.contributes.breakpoints.some((b) => b.language === "firn"));
  assert.ok(!manifest.contributes.keybindings.some((k) => k.key === "f5"));
});
