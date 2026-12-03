const fs = require("fs");
const path = require("path");
const vscode = require("vscode");

const REFERENCE_NAME = "FIRN-FOR-LLMS.md";

function referenceCandidates(context) {
  return [
    path.join(context.extensionPath, "docs", REFERENCE_NAME),
    path.join(context.extensionPath, "..", "..", "docs", REFERENCE_NAME),
  ];
}

async function openAiReference(context) {
  const found = referenceCandidates(context).find((candidate) => fs.existsSync(candidate));
  if (!found) {
    vscode.window.showWarningMessage("Firn reference for AI assistants not found in this installation.");
    return;
  }
  await vscode.commands.executeCommand("markdown.showPreview", vscode.Uri.file(found));
}

module.exports = { openAiReference, referenceCandidates };
