const vscode = require("vscode");
const server = require("./server");
const run = require("./run");
const debug = require("./debug");
const tasks = require("./tasks");
const { openAiReference } = require("./aireference");

function activate(context) {
  run.register(context);
  debug.register(context);
  tasks.register(context);
  context.subscriptions.push(
    vscode.commands.registerCommand("firn.restartServer", () => server.restartServer(context)),
    vscode.commands.registerCommand("firn.openAiReference", () => openAiReference(context)),
    vscode.workspace.onDidChangeConfiguration((event) => {
      if (event.affectsConfiguration("firn.compilerPath") || event.affectsConfiguration("firn.libPath") || event.affectsConfiguration("firn.formatterPath") || event.affectsConfiguration("firn.server.enabled")) {
        server.restartServer(context);
      }
    })
  );
  return server.startServer(context);
}

function deactivate() {
  return server.stopServer();
}

module.exports = { activate, deactivate };
