// Paths of the debug session, free of the vscode API so that node tests can reach them.
const path = require("path");

// One program per target, so that two projects do not overwrite each other's binary.
function debugProgramPath(target, tmpDir) {
  const name = path.basename(target).replace(/\.fi$/, "").replace(/[^A-Za-z0-9_-]/g, "_") || "program";
  let hash = 0;
  for (const c of path.resolve(target)) hash = (hash * 31 + c.charCodeAt(0)) >>> 0;
  return path.join(tmpDir, `firn-debug-${name}-${hash.toString(16)}`);
}

// Packaged: dap/ inside the extension; source tree: tools/dap.
function adapterScript(extensionPath, exists) {
  const packaged = path.join(extensionPath, "dap", "dap_server.py");
  return exists(packaged) ? packaged : path.join(extensionPath, "..", "..", "tools", "dap", "dap_server.py");
}

module.exports = { debugProgramPath, adapterScript };
