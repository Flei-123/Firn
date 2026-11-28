import { highlightSource } from "/highlight.js";
import { kindBefore } from "/tokenizer.js";
import { editFor } from "/editing.js";
import { applyEdit, replaceAll, editorState, keyInfo } from "/textedit.js";
import { symbolsOf, contextAt, suggest } from "/completion.js";
import { createPopup } from "/popup.js";
import { createMetrics } from "/metrics.js";
import { createLiveCheck } from "/livecheck.js";
import { createStatusBar } from "/statusbar.js";
import { createTooltip } from "/tooltip.js";
import { createTerminal } from "/terminal.js";
import { startSession } from "/session.js";
import { loadSaved, saveNow, createAutoSave, shortcutOf, downloadSource, readFile } from "/filestore.js";
import { normalize, shiftProblems, problemAt, errorLineSet } from "/problems.js";

const sourceBox = document.getElementById("source");
const highlightBox = document.getElementById("highlight");
const gutter = document.getElementById("gutter");
const codeHost = document.querySelector(".code");
const output = document.getElementById("output");
const runButton = document.getElementById("run");
const runLabel = document.getElementById("run-label");
const statusBox = document.getElementById("status");
const metaBox = document.getElementById("meta");
const examplesBox = document.getElementById("examples");
const downloadButton = document.getElementById("download");
const openButton = document.getElementById("open");
const openInput = document.getElementById("open-input");
const SAVED_FLASH_MS = 1500;
const CONFIRM_REPLACE = "Replace your edited code with this example?";
let baseline = "";
let baselineId = "";
let savedTimer = 0;
const autoSave = createAutoSave(() => sourceBox.value);
const SILENT_KINDS = new Set(["comment", "str", "esc", "spec", "attr"]);
const CLOSE_POPUP_KEYS = new Set(["ArrowLeft", "ArrowRight", "Home", "End", "PageUp", "PageDown"]);
const LINE_HEIGHT = 20;

let problems = [];
let renderedText = "";
let completionData = null;
let suppressCompletion = false;

const metrics = createMetrics(codeHost);
const popup = createPopup(sourceBox, codeHost, metrics, acceptCompletion);
const tooltip = createTooltip();
const statusBar = createStatusBar(jumpToProblem);
const liveCheck = createLiveCheck(() => sourceBox.value, showLiveResult, statusBar.busy);

function caretPosition() {
  const before = sourceBox.value.slice(0, sourceBox.selectionStart);
  return { line: before.split("\n").length, col: before.length - (before.lastIndexOf("\n") + 1) + 1 };
}

function render() {
  const errors = errorLineSet(problems);
  highlightBox.innerHTML = highlightSource(sourceBox.value, problems);
  gutter.innerHTML = sourceBox.value.split("\n").map((_, index) => `<div class="${errors.has(index + 1) ? "err" : ""}">${index + 1}</div>`).join("");
  statusBar.update(problems, caretPosition().line);
  renderedText = sourceBox.value;
  syncScroll();
}

function syncScroll() {
  highlightBox.scrollTop = sourceBox.scrollTop;
  highlightBox.scrollLeft = sourceBox.scrollLeft;
  gutter.scrollTop = sourceBox.scrollTop;
}

function setProblems(diagnostics) {
  problems = normalize(diagnostics);
  render();
}

function setSource(text) {
  problems = [];
  if (sourceBox.value === "") sourceBox.value = text;
  else replaceAll(sourceBox, text);
  render();
  saveNow(sourceBox.value);
  liveCheck.schedule();
}

function showLiveResult(result) {
  if (result === null) return;
  setProblems(result.diagnostics);
}

function updateCompletions(explicit) {
  if (!completionData || sourceBox.selectionStart !== sourceBox.selectionEnd) return popup.hide();
  const caret = sourceBox.selectionStart;
  if (SILENT_KINDS.has(kindBefore(sourceBox.value, caret))) return popup.hide();
  const context = contextAt(sourceBox.value, caret);
  const items = suggest(context, completionData, symbolsOf(sourceBox.value), explicit);
  if (items.length === 1 && items[0].label === context.prefix) return popup.hide();
  popup.show(items);
}

function acceptCompletion(item) {
  const caret = sourceBox.selectionStart;
  const prefix = contextAt(sourceBox.value, caret).prefix;
  const end = caret - prefix.length + item.label.length;
  suppressCompletion = true;
  applyEdit(sourceBox, { from: caret - prefix.length, to: caret, text: item.label, start: end, end });
  suppressCompletion = false;
  popup.hide();
  sourceBox.focus();
}

function handlePopupKey(event) {
  if (!popup.isOpen()) return false;
  if (event.key === "ArrowDown" || event.key === "ArrowUp") popup.move(event.key === "ArrowDown" ? 1 : -1);
  else if ((event.key === "Enter" || event.key === "Tab") && !event.shiftKey) acceptCompletion(popup.current());
  else if (event.key === "Escape") popup.hide();
  else return false;
  event.preventDefault();
  return true;
}

function flashSaved() {
  clearTimeout(savedTimer);
  statusBox.textContent = "Saved";
  savedTimer = setTimeout(() => { if (statusBox.textContent === "Saved") statusBox.textContent = ""; }, SAVED_FLASH_MS);
}

function onFileShortcut(event) {
  if (event.isComposing) return;
  const action = shortcutOf(keyInfo(event));
  if (!action) return;
  event.preventDefault();
  if (action === "download") {
    downloadSource(sourceBox.value);
    return;
  }
  autoSave.flush();
  flashSaved();
}

async function openSelectedFile() {
  const file = openInput.files[0];
  openInput.value = "";
  if (!file) return;
  setSource(await readFile(file));
  baseline = sourceBox.value;
}

function onKeyDown(event) {
  if (event.isComposing) return;
  const info = keyInfo(event);
  if (info.ctrl && info.key === "Enter") {
    event.preventDefault();
    run();
    return;
  }
  if (handlePopupKey(event)) return;
  if (info.ctrl && info.key === " ") {
    event.preventDefault();
    updateCompletions(true);
    return;
  }
  if (CLOSE_POPUP_KEYS.has(event.key)) popup.hide();
  const edit = editFor(editorState(sourceBox), info);
  if (!edit) return;
  event.preventDefault();
  if (edit.move) popup.hide();
  applyEdit(sourceBox, edit);
}

function onInput(event) {
  problems = shiftProblems(problems, renderedText, sourceBox.value);
  tooltip.hide();
  render();
  autoSave.schedule();
  liveCheck.schedule();
  const type = (event && event.inputType) || "";
  if (suppressCompletion || type.startsWith("history") || type === "insertFromPaste") popup.hide();
  else updateCompletions(false);
}

function onMouseMove(event) {
  const cell = metrics.cellAt(sourceBox, event.clientX, event.clientY);
  const found = problemAt(problems, sourceBox.value.split("\n"), cell.line, cell.col);
  if (found) tooltip.show(found, event.clientX, event.clientY);
  else tooltip.hide();
}

function onCaretMoved() {
  if (popup.isOpen() && sourceBox.selectionStart !== popup.anchor()) popup.hide();
  const { line, col } = caretPosition();
  statusBar.caret(line, col);
  statusBar.update(problems, line);
}

function element(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

function addBlock(label, text, className) {
  output.append(element("div", "label", label));
  output.append(element("pre", className, text));
}

function jumpToLine(line, col = 1, length = 0) {
  const lines = sourceBox.value.split("\n");
  const offset = lines.slice(0, line - 1).reduce((total, current) => total + current.length + 1, 0) + Math.max(0, col - 1);
  sourceBox.focus();
  sourceBox.setSelectionRange(offset, offset + length);
  sourceBox.scrollTop = Math.max(0, (line - 4) * LINE_HEIGHT);
  syncScroll();
  onCaretMoved();
}

function jumpToProblem(problem) {
  statusBar.closeList();
  jumpToLine(problem.line, problem.col, 0);
}

function addDiagnostics(result) {
  output.append(element("div", "label", "Compiler errors"));
  const located = result.diagnostics.filter((item) => item.line !== null);
  for (const item of located) {
    const button = element("button", "diag");
    const where = element("b", "", `line ${item.line}:${item.col}`);
    button.append(where, document.createTextNode(`  ${item.message}`));
    button.addEventListener("click", () => jumpToLine(item.line, item.col));
    output.append(button);
  }
  addBlock("Full compiler output", result.compiler_output, "fail");
}

const EXIT_MESSAGES = {
  stopped: "Stopped",
  timeout: (limits) => `Stopped: time limit of ${limits.total_s} s reached`,
  idle: (limits) => `Stopped: no input for ${limits.idle_s} s`,
  output_limit: (limits) => `Stopped: output limit of ${limits.output_kib} KiB reached`,
  disconnected: () => "Disconnected",
  signal: () => "Program was killed by the system",
};
const DEFAULT_LIMITS = { total_s: 60, idle_s: 30, output_kib: 64 };

let activeSession = null;
let runCounter = 0;
let sessionLimits = DEFAULT_LIMITS;

const terminal = createTerminal(output, {
  line: (text) => activeSession && activeSession.send(text),
  eof: () => activeSession && activeSession.eof(),
  interrupt: () => activeSession && activeSession.stop(),
});

function describeExit(result) {
  const message = EXIT_MESSAGES[result.reason];
  if (message) return [typeof message === "function" ? message(sessionLimits) : message, "fail"];
  if (result.code === 0) return ["Process exited with code 0", "pass"];
  return [`Process exited with code ${result.code}`, "fail"];
}

function setRunning(running) {
  runLabel.textContent = running ? "\u25A0 Stop" : "\u25B6 Run";
  runButton.dataset.running = running ? "1" : "";
  if (!running) statusBox.textContent = "";
}

function showFailure(result) {
  output.replaceChildren();
  setProblems(result.diagnostics);
  if (result.stage === "compile") {
    addDiagnostics(result);
    metaBox.textContent = `compile ${result.compile_ms} ms`;
  } else {
    addBlock("Error", result.compiler_output, "fail");
  }
  setRunning(false);
}

function showError(message) {
  output.replaceChildren();
  addBlock("Error", message, "fail");
  setRunning(false);
}

function sessionHandlers(runId) {
  const current = (action) => (data) => { if (runId === runCounter) action(data); };
  return {
    status: current(() => { statusBox.textContent = "compiling..."; }),
    started: current((data) => {
      sessionLimits = data.limits || DEFAULT_LIMITS;
      metaBox.textContent = `compile ${data.compile_ms} ms`;
      statusBox.textContent = "running...";
      setProblems([]);
      terminal.start();
    }),
    out: current((text) => terminal.write("out", text)),
    err: current((text) => terminal.write("err", text)),
    exit: current((data) => {
      const [text, className] = describeExit(data);
      terminal.finish(text, className);
      metaBox.textContent = `compile ${data.compile_ms} ms | run ${data.run_ms} ms`;
      setRunning(false);
      activeSession = null;
    }),
    failed: current((data) => { activeSession = null; showFailure(data); }),
    error: current((message) => { activeSession = null; showError(message); }),
  };
}

function stopSession() {
  if (!activeSession) return;
  activeSession.stop();
}

function run() {
  liveCheck.cancel();
  if (activeSession) activeSession.stop();
  if (activeSession) activeSession.close();
  runCounter += 1;
  output.replaceChildren(element("p", "hint", "Compiling..."));
  metaBox.textContent = "";
  setRunning(true);
  activeSession = startSession(sourceBox.value, sessionHandlers(runCounter));
}

function onRunClick() {
  if (runButton.dataset.running) stopSession();
  else run();
}

async function loadCompletions() {
  completionData = await (await fetch("/completions.json")).json();
}

async function loadExamples() {
  const examples = await (await fetch("/api/examples")).json();
  for (const example of examples) {
    examplesBox.append(new Option(example.title, example.id));
  }
  examplesBox.addEventListener("change", () => {
    const chosen = examples.find((example) => example.id === examplesBox.value);
    if (!chosen) return;
    if (sourceBox.value !== baseline && !confirm(CONFIRM_REPLACE)) {
      examplesBox.value = baselineId;
      return;
    }
    baselineId = chosen.id;
    baseline = chosen.source;
    setSource(chosen.source);
  });
  const saved = loadSaved();
  baselineId = examples[0].id;
  baseline = examples[0].source;
  setSource(saved !== null ? saved : baseline);
}

sourceBox.addEventListener("input", onInput);
sourceBox.addEventListener("keydown", onKeyDown);
sourceBox.addEventListener("scroll", () => { syncScroll(); popup.hide(); tooltip.hide(); });
sourceBox.addEventListener("blur", () => popup.hide());
sourceBox.addEventListener("mousedown", () => popup.hide());
sourceBox.addEventListener("mousemove", onMouseMove);
sourceBox.addEventListener("mouseleave", () => tooltip.hide());
document.addEventListener("selectionchange", () => { if (document.activeElement === sourceBox) onCaretMoved(); });
runButton.addEventListener("click", onRunClick);
downloadButton.addEventListener("click", () => downloadSource(sourceBox.value));
openButton.addEventListener("click", () => openInput.click());
openInput.addEventListener("change", openSelectedFile);
document.addEventListener("keydown", onFileShortcut, true);
window.addEventListener("pagehide", () => autoSave.flush());
document.addEventListener("keydown", (event) => {
  if ((event.ctrlKey || event.metaKey) && event.key === "Enter" && event.target !== sourceBox) {
    event.preventDefault();
    run();
  }
});
window.addEventListener("pagehide", () => { if (activeSession) activeSession.stop(); });
loadCompletions();
loadExamples();
