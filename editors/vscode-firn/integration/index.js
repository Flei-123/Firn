// Runs inside a real VS Code (see run.sh): editor features through the language
// server, then a debug session through F5's configuration provider.
const vscode = require("vscode");
const assert = require("assert");

const SOURCE = `struct Point {
    x: i64,
    y: i64,
}

fn add(left: i64, right: i64) -> i64 {
    let sum = left + right
    return sum
}

fn main() {
    var numbers = Vec[i64].new()
    let point = Point { x: 1, y: 2 }
    numbers.push(add(point.x, point.y))
}
`;
const BREAKPOINT_LINE = 7; // "return sum", zero based

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

// The language server and the debugger answer asynchronously: poll until they do.
async function until(what, probe, timeoutMs = 60000) {
  const end = Date.now() + timeoutMs;
  while (Date.now() < end) {
    const value = await probe();
    if (value) return value;
    await sleep(200);
  }
  throw new Error(`timeout: ${what}`);
}

function positionAfter(document, needle) {
  return document.positionAt(document.getText().indexOf(needle) + needle.length);
}

function query(command, ...args) {
  return vscode.commands.executeCommand(command, ...args);
}

async function checkEditor(document) {
  const uri = document.uri;
  await until("completion after a Vec value", async () => {
    const list = await query("vscode.executeCompletionItemProvider", uri, positionAfter(document, "numbers."), ".");
    return list.items.some((item) => (item.label.label || item.label) === "push");
  });
  await until("completion after a struct value", async () => {
    const list = await query("vscode.executeCompletionItemProvider", uri, positionAfter(document, "add(point."), ".");
    return list.items.some((item) => (item.label.label || item.label) === "y");
  });
  await until("signature help", async () => {
    const help = await query("vscode.executeSignatureHelpProvider", uri, positionAfter(document, "add(point.x, "), ",");
    return help && help.signatures[0].label.includes("right") && help.activeParameter === 1;
  });
  await until("document symbols", async () => {
    const symbols = await query("vscode.executeDocumentSymbolProvider", uri);
    return symbols && ["Point", "add", "main"].every((name) => symbols.some((s) => s.name === name));
  });
}

// Records the whole protocol traffic: a debug session that never stops is only explainable from it.
function trackDebugger() {
  const stops = [];
  const traffic = [];
  const record = (direction, message) => traffic.push(`${direction} ${JSON.stringify(message).slice(0, 300)}`);
  vscode.debug.registerDebugAdapterTrackerFactory("firn", {
    createDebugAdapterTracker: () => ({
      onWillReceiveMessage: (m) => record("->", m),
      onDidSendMessage: (m) => {
        record("<-", m);
        if (m.type === "event" && m.event === "stopped") stops.push(m.body);
      },
      onError: (error) => record("error", error.message),
      onExit: (code) => record("exit", code),
    }),
  });
  return { stops, traffic };
}

async function checkDebugger(document) {
  const location = new vscode.Location(document.uri, new vscode.Position(BREAKPOINT_LINE, 0));
  vscode.debug.addBreakpoints([new vscode.SourceBreakpoint(location)]);
  const { stops, traffic } = trackDebugger();
  const started = await vscode.debug.startDebugging(vscode.workspace.workspaceFolders[0], { type: "firn", request: "launch", name: "Firn: Debug" });
  console.log(`integration: debug session started: ${started}`);
  const stop = await until("stop at the breakpoint", () => stops[0]).catch((error) => {
    console.log(traffic.join("\n") || "no debug adapter traffic: the session never started");
    throw error;
  });
  const session = vscode.debug.activeDebugSession;
  const { stackFrames } = await session.customRequest("stackTrace", { threadId: stop.threadId });
  assert.strictEqual(stackFrames[0].line, BREAKPOINT_LINE + 1, "stopped on the wrong line");
  const { scopes } = await session.customRequest("scopes", { frameId: stackFrames[0].id });
  const { variables } = await session.customRequest("variables", { variablesReference: scopes[0].variablesReference });
  const sum = variables.find((v) => v.name === "sum");
  assert.ok(sum && sum.value.includes("3"), `variable sum: ${JSON.stringify(variables)}`);
  await vscode.debug.stopDebugging(session);
}

exports.run = async function run() {
  const [folder] = vscode.workspace.workspaceFolders;
  const main = vscode.Uri.joinPath(folder.uri, "src", "main.fi");
  await vscode.workspace.fs.writeFile(main, Buffer.from(SOURCE));
  const document = await vscode.workspace.openTextDocument(main);
  await vscode.window.showTextDocument(document);
  await checkEditor(document);
  console.log("integration: editor features ok");
  await checkDebugger(document);
  console.log("integration: debugger ok");
};
