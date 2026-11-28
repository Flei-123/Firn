import { check, finish } from "./harness.mjs";
import { loadStatic } from "./load.mjs";

const { shortcutOf } = await loadStatic("filestore.js");

const press = (key, extra = {}) => ({ key, ctrl: false, alt: false, shift: false, ...extra });

check("ctrl s saves", shortcutOf(press("s", { ctrl: true })), "save");
check("ctrl upper S with shift downloads", shortcutOf(press("S", { ctrl: true, shift: true })), "download");
check("plain s ignored", shortcutOf(press("s")), null);
check("ctrl alt s ignored", shortcutOf(press("s", { ctrl: true, alt: true })), null);
check("ctrl other key ignored", shortcutOf(press("d", { ctrl: true })), null);

finish();
