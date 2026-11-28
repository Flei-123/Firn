const STORAGE_KEY = "firn-playground:v1:source";
const LEGACY_KEY = "firn-playground-source";
const AUTOSAVE_DELAY_MS = 1000;
const DOWNLOAD_NAME = "main.fi";

export function loadSaved() {
  const current = localStorage.getItem(STORAGE_KEY);
  if (current !== null) return current;
  const legacy = localStorage.getItem(LEGACY_KEY);
  if (legacy !== null) localStorage.setItem(STORAGE_KEY, legacy);
  return legacy;
}

export function saveNow(text) {
  localStorage.setItem(STORAGE_KEY, text);
}

export function createAutoSave(getText) {
  let timer = 0;
  return {
    schedule() {
      clearTimeout(timer);
      timer = setTimeout(() => saveNow(getText()), AUTOSAVE_DELAY_MS);
    },
    flush() {
      clearTimeout(timer);
      saveNow(getText());
    },
  };
}

export function shortcutOf(info) {
  if (!info.ctrl || info.alt || info.key.toLowerCase() !== "s") return null;
  return info.shift ? "download" : "save";
}

export function downloadSource(text) {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(new Blob([text], { type: "text/plain;charset=utf-8" }));
  link.download = DOWNLOAD_NAME;
  document.body.append(link);
  link.click();
  link.remove();
  setTimeout(() => URL.revokeObjectURL(link.href), 0);
}

export function readFile(file) {
  return file.text();
}
