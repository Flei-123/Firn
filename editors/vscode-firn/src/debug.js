const vscode = require("vscode");
const cp = require("child_process");
const fs = require("fs");
const os = require("os");
const path = require("path");
const settings = require("./settings");
const { debugProgramPath, adapterScript } = require("./debugpaths");
const { runTarget } = require("./project");

const DEBUG_TYPE = "firn";
// Variables are only described in unoptimised builds (docs/DEBUGGER.md).
const DEBUG_BUILD_FLAG = "--no-opt";

function available(command) {
  return cp.spawnSync(command, ["--version"], { stdio: "ignore" }).status === 0;
}

// The adapter drives gdb over a pseudo terminal, which Windows does not have.
function debuggingSupported() {
  return process.platform === "linux" && available("gdb") && available("python3");
}

function activeTarget() {
  const editor = vscode.window.activeTextEditor;
  if (editor && editor.document.languageId === "firn") return runTarget(editor.document.uri.fsPath);
  return settings.workspaceRoot();
}

function build(target, output) {
  const args = ["build", target, DEBUG_BUILD_FLAG, "-o", output];
  const options = { env: settings.toolEnv(), shell: process.platform === "win32" };
  return new Promise((resolve, reject) => {
    cp.execFile(settings.firnCommand(), args, options, (error, stdout, stderr) => (error ? reject(new Error(stderr || stdout || error.message)) : resolve()));
  });
}

async function runInstead(reason) {
  if (reason) vscode.window.showInformationMessage(reason);
  await vscode.commands.executeCommand("firn.run");
  return undefined;
}

// F5 without launch.json arrives with an empty configuration.
function complete(config) {
  return { type: DEBUG_TYPE, request: "launch", name: "Firn: Debug", ...config };
}

const configurations = {
  resolveDebugConfiguration(_folder, config) {
    if (config.noDebug) return runInstead();
    if (!debuggingSupported()) return runInstead("Firn: debugging needs Linux with gdb and python3; running without the debugger.");
    return complete(config);
  },

  async resolveDebugConfigurationWithSubstitutedVariables(_folder, config) {
    const target = config.target || activeTarget();
    if (!target) return runInstead("Firn: open a .fi file or a project folder to debug.");
    if (settings.setting("saveBeforeRun")) await vscode.workspace.saveAll(false);
    const output = config.program || debugProgramPath(target, os.tmpdir());
    try {
      if (!config.program) await build(target, output);
    } catch (error) {
      vscode.window.showErrorMessage(`Firn: build failed: ${error.message.slice(0, 2000)}`);
      return undefined;
    }
    return { cwd: fs.statSync(target).isDirectory() ? target : path.dirname(target), ...config, program: output };
  },
};

function register(context) {
  const adapters = {
    createDebugAdapterDescriptor() {
      const script = adapterScript(context.extensionPath, fs.existsSync);
      const env = { ...settings.toolEnv(), FIRN_GDB: settings.setting("gdbPath") || "gdb" };
      return new vscode.DebugAdapterExecutable("python3", [script], { env });
    },
  };
  context.subscriptions.push(
    vscode.debug.registerDebugConfigurationProvider(DEBUG_TYPE, configurations),
    vscode.debug.registerDebugAdapterDescriptorFactory(DEBUG_TYPE, adapters)
  );
}

module.exports = { register, debuggingSupported, DEBUG_TYPE };
