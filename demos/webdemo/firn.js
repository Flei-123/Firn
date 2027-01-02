// SPDX-License-Identifier: MPL-2.0
// demos/webdemo/firn.js -- THE LOADER. The one file of this tree that is
// not Firn, and the reason is not a choice: a browser starts WebAssembly
// only from JavaScript. So this file does exactly what nothing else can do
// and nothing more -- it instantiates the module, answers its imports
// (lib/plat/web.fi and the runtime), puts the pixels the module hands over
// onto the <canvas>, passes the DOM's events in, and lends the module the
// browser's network (fetch, server-sent events), its address bar, its
// local storage and -- through one invisible text field -- its keyboard.
// Every decision is made in Firn (lib/plat/web.fi, lib/fui/*, the page).
//
// URL parameters, for tests: ?w=1240&h=720 fixes the size (CSS pixels),
// ?theme=light|dark overrides the system preference, ?wasm= and ?font=
// load other files (defaults: data-wasm / data-font of the <script> tag).
// `window.firnFrames` counts the pictures presented; `body[data-ready]`
// says that one was painted after fonts and assets had arrived.
'use strict';

const firnTag = document.currentScript;
(async () => {
    const q = new URLSearchParams(location.search);
    const canvas = document.getElementById('firn');
    canvas.style.outline = 'none'; // the page paints its own focus ring, the browser's frame does not exist natively
    // One context per canvas, chosen by the module: WebGL2 when it asked
    // for the GPU (firn_gl_init), else the 2d context for putImageData --
    // made on first use, since a canvas that has one cannot get the other.
    let g2 = null;
    const ctx2d = () => g2 || (g2 = canvas.getContext('2d', { alpha: false }));
    const utf8 = new TextEncoder();
    const text = new TextDecoder();
    let mem = null, x = null, compiledMod = null; // the memory, exports, and compiled module
    let workerUrl = null; // lazy Blob URL for Web Worker threads (`firn.thread_spawn`)
    let clipKeep = null; // the last copy the browser refused (firn_web_clip_write)
    let notifySeq = 0; const notes = {}; // the live Notifications by number (firn_web_notify)
    const isShared = () => typeof SharedArrayBuffer !== 'undefined' && mem && mem.buffer instanceof SharedArrayBuffer;
    const bytes = (p, n) => new Uint8Array(mem.buffer, p >>> 0, n >>> 0);
    const unshared = (p, n) => isShared() ? bytes(p, n).slice() : bytes(p, n);
    const str = (p, n) => text.decode(bytes(p, n).slice());
    const give = (v) => { // octets into the module: [address, length]
        const b = typeof v === 'string' ? utf8.encode(v) : v;
        if (!b.length) return [0, 0];
        const p = x.firn_web_alloc(b.length);
        bytes(p, b.length).set(b);
        return [p, b.length];
    };
    const put = (v, p, cap) => { // octets into a buffer of the module
        const b = utf8.encode(v || '').subarray(0, cap);
        bytes(p, b.length).set(b);
        return b.length;
    };
    class Exit { constructor(code) { this.code = code; } }

    // write(fd, buf, len): standard output and error go to the console.
    const lines = { 1: '', 2: '' };
    const dec = { 1: new TextDecoder(), 2: new TextDecoder() };
    const spawnWorker = (arg, stackTop, ctid) => {
        if (!compiledMod || !mem || typeof Worker === 'undefined' || !isShared()) return -11;
        if (!workerUrl) {
            const code = `'use strict';
self.onmessage = (ev) => {
  const { mod, memory, arg, stackTop, ctid } = ev.data;
  const dec = { 1: new TextDecoder(), 2: new TextDecoder() };
  const lines = { 1: '', 2: '' };
  const bytes = (p, n) => new Uint8Array(memory.buffer, p >>> 0, n >>> 0);
  const sleeper = new Int32Array(new SharedArrayBuffer(4));
  class Exit { constructor(code) { this.code = code; } }
  const firn = {
    write(fd, p, n) {
      if (fd !== 1 && fd !== 2) return -9;
      lines[fd] += dec[fd].decode(bytes(p, n).slice(), { stream: true });
      let i;
      while ((i = lines[fd].indexOf('\\n')) >= 0) {
        (fd === 1 ? console.log : console.error)(lines[fd].slice(0, i));
        lines[fd] = lines[fd].slice(i + 1);
      }
      return n;
    },
    read() { return 0; },
    exit(code) { throw new Exit(code); },
    clock_ns(clk) { return BigInt(Math.round((clk === 0 ? Date.now() : performance.now()) * 1e6)); },
    random(p, n) {
      for (let k = 0; k < n; k += 65536) {
        const tmp = new Uint8Array(Math.min(65536, n - k));
        crypto.getRandomValues(tmp);
        bytes(p + k, tmp.length).set(tmp);
      }
      return n;
    },
    sleep_ns(ns) {
      const ms = Number(ns / 1000000n);
      if (ms > 0) Atomics.wait(sleeper, 0, 0, ms);
      return 0;
    },
    thread_spawn(a, s, c) { self.postMessage({ spawn: [a >>> 0, s >>> 0, c >>> 0] }); return 1; },
  };
  const env = new Proxy({ memory }, { get(t, k) { return k in t ? t[k] : () => 0; } });
  try {
    const inst = new WebAssembly.Instance(mod, { firn, env });
    inst.exports.__thread_start_wasm(arg >>> 0, stackTop >>> 0, ctid >>> 0);
  } catch (e) {
    if (!(e instanceof Exit)) console.error('firn worker:', e);
    if (ctid) {
      const i32 = new Int32Array(memory.buffer);
      Atomics.store(i32, (ctid >>> 0) >>> 2, 0);
      Atomics.notify(i32, (ctid >>> 0) >>> 2, 0x7fffffff);
    }
  }
  self.close();
};`;
            workerUrl = URL.createObjectURL(new Blob([code], { type: 'application/javascript' }));
        }
        try {
            const w = new Worker(workerUrl);
            w.onmessage = (ev) => {
                if (ev.data && ev.data.spawn) spawnWorker(...ev.data.spawn);
            };
            w.postMessage({ mod: compiledMod, memory: mem, arg: arg >>> 0, stackTop: stackTop >>> 0, ctid: ctid >>> 0 });
            return 1;
        } catch (e) {
            return -11;
        }
    };
    const firn = {
        write(fd, p, n) {
            if (fd !== 1 && fd !== 2) return -9;
            lines[fd] += dec[fd].decode(unshared(p, n), { stream: true });
            let i;
            while ((i = lines[fd].indexOf('\n')) >= 0) {
                (fd === 1 ? console.log : console.error)(lines[fd].slice(0, i));
                lines[fd] = lines[fd].slice(i + 1);
            }
            return n;
        },
        read() { return 0; }, // a page has no standard input: end of file
        exit(code) { throw new Exit(code); },
        clock_ns(clk) {
            return BigInt(Math.round((clk === 0 ? Date.now() : performance.now()) * 1e6));
        },
        random(p, n) {
            for (let k = 0; k < n; k += 65536) {
                const len = Math.min(65536, n - k);
                if (isShared()) {
                    const tmp = new Uint8Array(len);
                    crypto.getRandomValues(tmp);
                    bytes(p + k, len).set(tmp);
                } else {
                    crypto.getRandomValues(bytes(p + k, len));
                }
            }
            return n;
        },
        sleep_ns(ns) { // there is no sleeping on a page: wait it out
            const until = performance.now() + Number(ns) / 1e6;
            while (performance.now() < until) { /* spin */ }
            return 0;
        },
        thread_spawn: spawnWorker,
    };
    // THE FRAME CLOCK (lib/plat/web.fi, ONLY WHAT CHANGED): no loop of
    // our own. A frame is asked for when something came in and afterwards
    // only while the module answers FRAME_AGAIN (bit 1) or set a timer --
    // a page that sits still costs nothing, not even a call per frame. A
    // module without firn_web_clock gets the old loop.
    let raf = 0, wakeT = 0, wakeAt = 0, onDemand = false, started = false;
    const tick = (t) => {
        raf = 0;
        const r = x.firn_web_frame(t);
        if (aria.active) aria.active();
        if (started && window.firnFrames) document.body.dataset.ready = 'yes';
        if (!onDemand || (r & 2)) frame();
    };
    const frame = () => { if (!raf) raf = requestAnimationFrame(tick); };
    // the frame that is waiting, now and not at the next animation frame
    const flushFrame = () => { if (raf) { cancelAnimationFrame(raf); tick(performance.now()); } };
    const ev = (r) => { frame(); return r; };
    let frames = 0, es = null;
    const ta = document.createElement('textarea'); // the keyboard's door
    const aria = { active: null, field: null }; // filled by webaria.js, once a screen reader asked
    const MARK = '​'; // the marker letter of the unmirrored field (below)
    // Where the page wants the keyboard (CSS px, null = nowhere), and whether a finger or pen is on the glass.
    let keyboard = null, fingerDown = false;
    const focusField = () => {
        const field = (aria.field && aria.field()) || ta; // the mirrored field, once a reader asked
        if (document.activeElement !== field) field.focus({ preventScroll: true });
    };
    // A phone opens its keyboard only for focus() inside the release of a finger (a press is no user
    // activation), and only when that finger is on the field: a field that merely has the focus stays quiet.
    const releaseFinger = (e) => {
        flushFrame(); // the press may have moved the field's focus; only the next picture says where it is
        fingerDown = false; // only now: the frame above must not focus the field on its own
        const k = keyboard;
        if (!k || e.offsetX < k.x || e.offsetX >= k.x + k.w || e.offsetY < k.y || e.offsetY >= k.y + k.h) return;
        if (document.activeElement === ta) ta.blur(); // focus() on the focused field does not bring a closed keyboard back
        focusField();
    };
    // THE MIRRORED FIELD (web_edit_mode on). The field holds the page's whole
    // line; every change -- a letter, a word Gboard completed, the caret the
    // keyboard's space bar slid, a selection a finger dragged -- goes to the
    // page whole, as octets: text, caret, anchor, the word being composed.
    // What the page changes itself comes back through editSet. The field is
    // transparent and lies exactly over the painted one (the page's face,
    // size, line height and insets): the page paints, the field edits.
    const PAGE_KEYS = new Set(['Enter', 'Escape', 'Tab', 'PageUp', 'PageDown']);
    let mirror = false, composing = false, compText = '', lastSent = '';
    const octs = (v, i) => utf8.encode(v.slice(0, i)).length;
    const units = (v, o) => { const b = utf8.encode(v); return text.decode(b.subarray(0, Math.min(o, b.length))).length; };
    const sel = () => {
        const s0 = ta.selectionStart, e0 = ta.selectionEnd;
        return ta.selectionDirection === 'backward' ? [s0, e0] : [e0, s0]; // [caret, anchor]
    };
    const editSend = () => {
        if (!mirror) return;
        const v = ta.value;
        const [c, a] = sel();
        let ca = 0, cb = 0;
        if (composing && compText) { // the composed word ends at the caret
            const end = ta.selectionEnd, st = end - compText.length;
            if (st >= 0 && v.slice(st, end) === compText) { ca = octs(v, st); cb = octs(v, end); }
        }
        const oc = octs(v, c), oa = octs(v, a);
        const k = v + '\u0000' + oc + ',' + oa + ',' + ca + ',' + cb;
        if (k === lastSent) return;
        lastSent = k;
        ev(x.firn_web_edit(...give(v), oc, oa, ca, cb));
    };
    ta.addEventListener('compositionstart', () => { composing = true; compText = ''; });
    ta.addEventListener('compositionupdate', (e) => { compText = e.data || ''; });
    document.addEventListener('selectionchange', () => { if (mirror && document.activeElement === ta) editSend(); });
    const editSet = (v, cur, anc, scroll) => {
        if (!mirror) return;
        const c = units(v, cur), a = units(v, anc);
        if (ta.value !== v) ta.value = v;
        const s0 = Math.min(c, a), e0 = Math.max(c, a);
        if (ta.selectionStart !== s0 || ta.selectionEnd !== e0) ta.setSelectionRange(s0, e0, c < a ? 'backward' : 'forward');
        ta.scrollTop = scroll;
        lastSent = v + '\u0000' + cur + ',' + anc + ',0,0';
    };
    const selStyle = document.createElement('style');
    selStyle.textContent = 'textarea.firn-edit::selection{background:transparent;color:transparent}';
    document.head.appendChild(selStyle);
    const editMode = (on, font, line, left, top, right) => {
        if (on) {
            mirror = true;
            ta.classList.add('firn-edit');
            Object.assign(ta.style, { opacity: 1, pointerEvents: 'auto', boxSizing: 'border-box', fontFamily: 'FirnText, Inter, sans-serif',
                fontSize: font + 'px', lineHeight: line + 'px', paddingLeft: left + 'px', paddingTop: top + 'px',
                paddingRight: right + 'px', paddingBottom: '0px', whiteSpace: 'pre-wrap', overflowWrap: 'break-word',
                overflow: 'hidden', color: 'transparent', caretColor: 'transparent', background: 'transparent',
                outline: 'none', letterSpacing: '0px', fontKerning: 'normal' });
            ta.setAttribute('autocorrect', 'on'); ta.setAttribute('spellcheck', 'true');
        } else if (mirror) {
            mirror = false; composing = false; compText = ''; lastSent = '';
            ta.classList.remove('firn-edit');
            Object.assign(ta.style, { opacity: 0, pointerEvents: 'none', padding: '0px', fontSize: '16px', lineHeight: 'normal' });
            ta.value = MARK;
            ta.setSelectionRange(1, 1);
        }
    };
    // THE PICTURE, wrapped once: an ImageData over the module's own memory
    // (no copy), made again only when the memory grew (its buffer is then a
    // new one) or the canvas got another size.
    let img = null;
    const image = (p, w, h) => {
        if (isShared()) {
            // Canvas2D ImageData rejects SharedArrayBuffer views: reuse one unshared copy buffer.
            if (!img || img.width !== w || img.height !== h || img.firnShared !== true) {
                img = new ImageData(w, h);
                img.firnShared = true;
            }
            img.data.set(new Uint8ClampedArray(mem.buffer, p >>> 0, w * h * 4));
            return img;
        }
        if (!img || img.data.buffer !== mem.buffer || img.firnP !== p || img.width !== w || img.height !== h) {
            img = new ImageData(new Uint8ClampedArray(mem.buffer, p >>> 0, w * h * 4), w, h);
            img.firnP = p;
        }
        return img;
    };
    const env = {
        firn_web_present(p, w, h) {
            if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h; }
            ctx2d().putImageData(image(p, w, h), 0, 0);
            window.firnFrames = ++frames;
        },
        // Only the rectangle that changed goes over (the dirty rectangle of
        // putImageData); a canvas that got a new size takes the whole picture.
        firn_web_present_rect(p, w, h, rx, ry, rw, rh) {
            if (canvas.width !== w || canvas.height !== h) return env.firn_web_present(p, w, h);
            ctx2d().putImageData(image(p, w, h), 0, 0, rx, ry, rw, rh);
            window.firnFrames = ++frames;
        },
        // A timer of the page: a frame in `ms` milliseconds (the earliest wins).
        firn_web_wake(ms) {
            const at = performance.now() + ms;
            if (wakeT && at >= wakeAt) return;
            if (wakeT) clearTimeout(wakeT);
            wakeAt = at;
            wakeT = setTimeout(() => { wakeT = 0; frame(); }, Math.max(0, ms));
        },
        firn_web_fetch(id, mp, mn, up, un, bp, bn) {
            const o = { method: str(mp, mn) || 'GET', credentials: 'same-origin', cache: 'no-store',
                headers: { Accept: 'application/json' } };
            if (bn) { o.body = bytes(bp, bn).slice(); o.headers['Content-Type'] = 'application/json'; }
            fetch(str(up, un), o).then(async (r) => [r.status, new Uint8Array(await r.arrayBuffer())])
                .catch(() => [0, new Uint8Array(0)])
                .then(([st, b]) => ev(x.firn_web_fetch_done(id, st, ...give(b))));
        },
        firn_web_stream_open(up, un) {
            if (es) es.close();
            const s = es = new EventSource(str(up, un));
            const on = (name) => s.addEventListener(name, (e) => { if (s === es) ev(x.firn_web_stream_event(...give(name), ...give(e.data || ''))); });
            ['ready', 'msg', 'ping'].forEach(on);
            s.onopen = () => { if (s === es) ev(x.firn_web_stream_state(1)); };
            s.onerror = () => { if (s !== es) return; s.close(); es = null; ev(x.firn_web_stream_state(0)); };
        },
        firn_web_stream_close() { if (es) { es.close(); es = null; } },
        firn_web_navigate(up, un) { location.assign(str(up, un)); },
        firn_web_keyboard(show, cx, cy, cw, ch) {
            Object.assign(ta.style, { left: cx + 'px', top: cy + 'px', width: cw + 'px', height: ch + 'px' });
            keyboard = show ? { x: cx, y: cy, w: cw, h: ch } : null;
            if (!show) { if (document.activeElement === ta) canvas.focus({ preventScroll: true }); } else if (!fingerDown) focusField();
        },
        firn_web_location(p, cap) { return put(location.pathname + location.search, p, cap); },
        firn_web_lang(p, cap) { return put(navigator.language || '', p, cap); },
        // minutes EAST of UTC at one instant (lib/plat/web.fi web_tz_offset)
        firn_web_tz(lo, hi) { return -new Date(((hi >>> 0) * 4294967296 + (lo >>> 0)) * 1000).getTimezoneOffset() | 0; },
        firn_web_store_get(kp, kn, p, cap) { try { return put(localStorage.getItem(str(kp, kn)), p, cap); } catch (e) { return 0; } },
        firn_web_store_set(kp, kn, p, n) { try { localStorage.setItem(str(kp, kn), str(p, n)); } catch (e) { /* private mode */ } },
        firn_web_cursor(k) { canvas.style.cursor = ['default', 'pointer', 'text', 'grab', 'grabbing', 'zoom-in', 'crosshair', 'wait', 'ew-resize', 'ns-resize', 'move', 'not-allowed', 'copy'][k] || 'default'; },
        // THE FIELD THE KEYBOARD REALLY EDITS (lib/plat/web.fi web_edit_mode):
        // the text field holds the page's whole line and lies over its field
        firn_web_edit_mode(on, font, line, left, top, right) { editMode(on, font, line, left, top, right); },
        firn_web_edit_wrap(on) { if (mirror) Object.assign(ta.style, on ? { whiteSpace: 'pre-wrap', overflowWrap: 'break-word' } : { whiteSpace: 'pre', overflowWrap: 'normal' }); },
        firn_web_edit_set(p, n, cur, anc, scroll) { editSet(str(p, n), cur, anc, scroll); },
        // THE SYSTEM CLIPBOARD (lib/plat/webclip.fi). Text through
        // writeText/readText, image/png and a page's own types through
        // ClipboardItem ("web <type>" is Chromium's custom format). What the
        // browser refuses stays in `clipKeep` for the page's own next read.
        firn_web_clip_write(mp, mn, p, n) {
            const type = str(mp, mn), data = bytes(p, n).slice();
            clipKeep = { type, data };
            const c = navigator.clipboard;
            if (!c) return 0;
            const isText = /^text\/plain\b/.test(type);
            let job;
            if (isText) job = c.writeText(text.decode(data));
            else if (typeof ClipboardItem === 'undefined') return 0;
            else if (type === 'image/png') job = c.write([new ClipboardItem({ 'image/png': new Blob([data], { type }) })]);
            else job = c.write([new ClipboardItem({ ['web ' + type]: new Blob([data], { type }),
                'text/plain': new Blob([data], { type: 'text/plain' }) })])
                .catch(() => c.write([new ClipboardItem({ 'text/plain': new Blob([data], { type: 'text/plain' }) })]));
            job.then(() => { clipKeep = null; }, () => { /* refused: clipKeep answers the page itself */ });
            return 1;
        },
        firn_web_clip_read(mp, mn) {
            const type = str(mp, mn);
            const isText = /^text\/plain\b/.test(type);
            const answer = (b, ok) => ev(x.firn_web_clip(...give(type), ...give(b), ok ? 1 : 0));
            const kept = () => { const k = clipKeep; if (k && (k.type === type || (isText && /^text\/plain\b/.test(k.type)))) answer(k.data, true); else answer(new Uint8Array(0), false); };
            const c = navigator.clipboard;
            if (!c) return kept();
            if (isText) { c.readText().then((t) => answer(utf8.encode(t), true), kept); return; }
            if (!c.read) return kept();
            c.read({ unsanitized: ['web ' + type] }).catch(() => c.read()).then(async (items) => {
                for (const it of items) for (const t of [type, 'web ' + type])
                    if (it.types.includes(t)) return answer(new Uint8Array(await (await it.getType(t)).arrayBuffer()), true);
                kept();
            }, kept);
        },
        // THE SYSTEM DIALOGS AND NOTIFICATIONS (lib/plat/webdialog.fi). A message box is alert/confirm
        // (synchronous); a colour and files are inputs that answer later through firn_web_dialog; a
        // notification is a Notification whose click and close come back the same way.
        firn_web_dialog_message(kind, tp, tn, xp, xn, buttons) {
            const title = str(tp, tn), body = str(xp, xn);
            const msg = title ? title + '\n\n' + body : body;
            try {
                if (buttons === 0) { alert(msg); return 1; }
                if (buttons === 1) return confirm(msg) ? 1 : 2;
                if (buttons === 2) return confirm(msg) ? 3 : 4;
            } catch (e) { /* a page that may not show boxes */ }
            return 0;
        },
        firn_web_dialog_color(tp, tn, rgb) {
            const answer = (hex, ok) => ev(x.firn_web_dialog(...give('color'), ...give(hex), ok ? 1 : 0, 0));
            const inp = document.createElement('input');
            inp.type = 'color';
            inp.id = 'firn-dialog-color';
            inp.value = '#' + ((rgb >>> 0) & 0xFFFFFF).toString(16).padStart(6, '0');
            inp.style.cssText = 'position:fixed;left:-100px;top:-100px;opacity:0';
            document.body.appendChild(inp);
            const done = (hex, ok) => { inp.remove(); answer(hex, ok); };
            inp.addEventListener('change', () => done(inp.value.replace('#', ''), true));
            inp.addEventListener('cancel', () => done('', false));
            try { inp.click(); } catch (e) { inp.remove(); return 0; }
            return 1;
        },
        firn_web_dialog_file(ap, an, multi) {
            const inp = document.createElement('input');
            inp.type = 'file';
            inp.id = 'firn-dialog-file';
            inp.accept = str(ap, an);
            inp.multiple = !!multi;
            inp.style.cssText = 'position:fixed;left:-100px;top:-100px;opacity:0';
            document.body.appendChild(inp);
            inp.addEventListener('change', async () => {
                const files = Array.from(inp.files);
                inp.remove();
                for (let i = 0; i < files.length; i++) {
                    const data = new Uint8Array(await files[i].arrayBuffer());
                    ev(x.firn_web_dialog(...give(files[i].name), ...give(data), 1, i));
                }
                ev(x.firn_web_dialog(0, 0, 0, 0, files.length ? 2 : 0, 0));
            });
            inp.addEventListener('cancel', () => { inp.remove(); ev(x.firn_web_dialog(0, 0, 0, 0, 0, 0)); });
            try { inp.click(); } catch (e) { inp.remove(); return 0; }
            return 1;
        },
        firn_web_dialog_dir() {
            const MAX_ENTRIES = 100000;
            let count = 0;
            const item = (path, isDir, size, modified) => {
                if (count >= MAX_ENTRIES) return;
                count++;
                const rec = new Uint8Array(16);
                const view = new DataView(rec.buffer);
                view.setBigUint64(0, BigInt(size), true);
                view.setBigInt64(8, BigInt(Math.trunc(modified)), true);
                ev(x.firn_web_dialog(...give(path), ...give(rec), 3, isDir ? 1 : 0));
            };
            const end = () => ev(x.firn_web_dialog(0, 0, 0, 0, 4, count));
            const cancel = () => ev(x.firn_web_dialog(0, 0, 0, 0, 5, 0));
            const walk = async (handle, path) => {
                item(path, true, 0, 0);
                for await (const [name, child] of handle.entries()) {
                    if (child.kind === 'directory') {
                        await walk(child, path + '/' + name);
                    } else {
                        const file = await child.getFile();
                        item(path + '/' + name, false, file.size, file.lastModified);
                    }
                }
            };
            if (window.showDirectoryPicker) {
                window.showDirectoryPicker().then(async (handle) => {
                    await walk(handle, handle.name);
                    end();
                }, cancel);
                return 1;
            }
            const inp = document.createElement('input');
            inp.type = 'file';
            inp.id = 'firn-dialog-dir';
            inp.webkitdirectory = true;
            inp.style.cssText = 'position:fixed;left:-100px;top:-100px;opacity:0';
            document.body.appendChild(inp);
            inp.addEventListener('change', () => {
                const files = Array.from(inp.files);
                inp.remove();
                if (!files.length) { cancel(); return; }
                const seen = new Set();
                for (const file of files) {
                    const parts = file.webkitRelativePath.split('/');
                    for (let i = 1; i < parts.length; i++) {
                        const dir = parts.slice(0, i).join('/');
                        if (!seen.has(dir)) { seen.add(dir); item(dir, true, 0, 0); }
                    }
                    item(file.webkitRelativePath, false, file.size, file.lastModified);
                }
                end();
            });
            inp.addEventListener('cancel', () => { inp.remove(); cancel(); });
            try { inp.click(); } catch (e) { inp.remove(); return 0; }
            return 1;
        },
        firn_web_notify(tp, tn, bp, bn, ip, inn, tagp, tagn) {
            if (typeof Notification === 'undefined') return 0;
            if (Notification.permission === 'default') { Notification.requestPermission(); return 0; }
            if (Notification.permission !== 'granted') return 0;
            const opts = { body: str(bp, bn) };
            if (inn) opts.icon = str(ip, inn);
            if (tagn) opts.tag = str(tagp, tagn);
            let n;
            try { n = new Notification(str(tp, tn), opts); } catch (e) { return 0; }
            const id = ++notifySeq;
            notes[id] = n;
            window.firnNotes = notes;           // the test of a page can reach them
            n.onclick = () => ev(x.firn_web_dialog(...give('notify-click'), 0, 0, 1, id));
            n.onclose = () => { delete notes[id]; ev(x.firn_web_dialog(...give('notify-close'), 0, 0, 1, id)); };
            return id;
        },
        firn_web_download(np, nn, mp, mn, p, n) {
            try {
                const name = str(np, nn), mime = str(mp, mn) || 'application/octet-stream';
                const blob = new Blob([bytes(p, n).slice()], { type: mime });
                const url = URL.createObjectURL(blob);
                const a = document.createElement('a');
                a.href = url;
                a.download = name;
                a.style.display = 'none';
                document.body.appendChild(a);
                a.click();
                a.remove();
                setTimeout(() => URL.revokeObjectURL(url), 30000);
                (window.firnDownloads = window.firnDownloads || []).push({ name, mime, size: blob.size });
                return 1;
            } catch (e) { return 0; }
        },
        firn_web_notify_close(id) {
            const n = notes[id];
            if (!n) return 0;
            n.close();
            return 1;
        },
    };

    // THE GPU (lib/plat/webgl.fi, lib/fui/gpu.fi): WebGL2, one host call per
    // GL call, no logic here. Objects cross as numbers (index into `O`).
    // A frame the module drew on the GPU is on the canvas when the frame
    // callback returns; `window.firnFrames` counts it (firn_gl_present).
    let gl = null;
    const O = [null];
    const obj = (o) => { if (!o) return 0; O.push(o); return O.length - 1; };
    const u8 = (p, n) => isShared() ? new Uint8Array(mem.buffer, p >>> 0, n >>> 0).slice() : new Uint8Array(mem.buffer, p >>> 0, n >>> 0);
    Object.assign(env, {
        firn_gl_init(flags) {
            if (gl) return 1;
            if (q.get('gl') === '0') return 0;
            try {
                gl = canvas.getContext('webgl2', { alpha: false, antialias: false, depth: false, stencil: false,
                    premultipliedAlpha: true, preserveDrawingBuffer: false, powerPreference: 'high-performance' });
            } catch (e) { gl = null; }
            if (gl) {
                // present = the frame ends: count it for the tests
                // a lost context (a phone put the tab away): wait for it to
                // come back, then the module makes its GPU objects anew
                canvas.addEventListener('webglcontextlost', (e) => { e.preventDefault(); console.error('firn: WebGL context lost'); });
                canvas.addEventListener('webglcontextrestored', () => {
                    for (let i = 1; i < O.length; i++) O[i] = null;
                    O.length = 1;
                    ev(x.firn_web_gl_restored());
                });
                window.firnGpu = true;
            }
            return gl ? 1 : 0;
        },
        firn_gl_size(w, h) { if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h; } },
        firn_gl_program(vp, vn, fp, fn, lp, lcap) {
            const mk = (type, src) => {
                const sh = gl.createShader(type);
                gl.shaderSource(sh, src); gl.compileShader(sh);
                if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) { put(gl.getShaderInfoLog(sh), lp, lcap); return null; }
                return sh;
            };
            const vs = mk(gl.VERTEX_SHADER, str(vp, vn)); if (!vs) return 0;
            const fs = mk(gl.FRAGMENT_SHADER, str(fp, fn)); if (!fs) { gl.deleteShader(vs); return 0; }
            const pr = gl.createProgram();
            gl.attachShader(pr, vs); gl.attachShader(pr, fs); gl.linkProgram(pr);
            gl.deleteShader(vs); gl.deleteShader(fs);
            if (!gl.getProgramParameter(pr, gl.LINK_STATUS)) { put(gl.getProgramInfoLog(pr), lp, lcap); gl.deleteProgram(pr); return 0; }
            return obj(pr);
        },
        firn_gl_use_program(p) { gl.useProgram(O[p]); },
        firn_gl_uniform_location(p, np, nn) { return obj(gl.getUniformLocation(O[p], str(np, nn))); },
        firn_gl_uniform1i(l, v) { gl.uniform1i(O[l], v); },
        firn_gl_uniform1f(l, v) { gl.uniform1f(O[l], v); },
        firn_gl_uniform2f(l, a, b) { gl.uniform2f(O[l], a, b); },
        firn_gl_uniform4f(l, a, b, c, d) { gl.uniform4f(O[l], a, b, c, d); },
        firn_gl_create_buffer() { return obj(gl.createBuffer()); },
        firn_gl_bind_buffer(t, b) { gl.bindBuffer(t, O[b]); },
        firn_gl_buffer_data(t, p, n, u) { if (p) gl.bufferData(t, u8(p, n), u); else gl.bufferData(t, n, u); },
        firn_gl_buffer_sub_data(t, off, p, n) { gl.bufferSubData(t, off, u8(p, n)); },
        firn_gl_create_vertex_array() { return obj(gl.createVertexArray()); },
        firn_gl_bind_vertex_array(v) { gl.bindVertexArray(O[v]); },
        firn_gl_enable_vertex_attrib_array(i) { gl.enableVertexAttribArray(i); },
        firn_gl_vertex_attrib_pointer(i, size, ty, norm, stride, off) { gl.vertexAttribPointer(i, size, ty, !!norm, stride, off); },
        firn_gl_vertex_attrib_divisor(i, d) { gl.vertexAttribDivisor(i, d); },
        firn_gl_create_texture() { return obj(gl.createTexture()); },
        firn_gl_bind_texture(t, x) { gl.bindTexture(t, O[x]); },
        firn_gl_active_texture(u) { gl.activeTexture(u); },
        firn_gl_tex_image_2d(t, l, ifmt, w, h, fmt, ty, p, n) {
            gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
            gl.texImage2D(t, l, ifmt, w, h, 0, fmt, ty, p ? u8(p, n) : null);
        },
        firn_gl_tex_sub_image_2d(t, l, x, y, w, h, fmt, ty, p, n, rl) {
            gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
            gl.pixelStorei(gl.UNPACK_ROW_LENGTH, rl);
            gl.texSubImage2D(t, l, x, y, w, h, fmt, ty, u8(p, n));
            gl.pixelStorei(gl.UNPACK_ROW_LENGTH, 0);
        },
        firn_gl_tex_parameteri(t, pn, v) { gl.texParameteri(t, pn, v); },
        firn_gl_create_framebuffer() { return obj(gl.createFramebuffer()); },
        firn_gl_bind_framebuffer(t, f) { gl.bindFramebuffer(t, f ? O[f] : null); },
        firn_gl_framebuffer_texture_2d(t, at, tt, x, l) { gl.framebufferTexture2D(t, at, tt, O[x], l); },
        firn_gl_check_framebuffer_status(t) { return gl.checkFramebufferStatus(t); },
        firn_gl_blit_framebuffer(a, b, c, d, e, f, g_, h, m, fl) {
            gl.blitFramebuffer(a, b, c, d, e, f, g_, h, m, fl);
            // the picture onto the screen: the default framebuffer drawn
            if (gl.getParameter(gl.DRAW_FRAMEBUFFER_BINDING) === null) window.firnFrames = ++frames;
        },
        firn_gl_copy_tex_sub_image_2d(t, l, a, b, c, d, e, f) { gl.copyTexSubImage2D(t, l, a, b, c, d, e, f); },
        firn_gl_viewport(x, y, w, h) { gl.viewport(x, y, w, h); },
        firn_gl_scissor(x, y, w, h) { gl.scissor(x, y, w, h); },
        firn_gl_enable(c) { gl.enable(c); },
        firn_gl_disable(c) { gl.disable(c); },
        firn_gl_blend_func_separate(a, b, c, d) { gl.blendFuncSeparate(a, b, c, d); },
        firn_gl_clear_color(r, g_, b, a) { gl.clearColor(r, g_, b, a); },
        firn_gl_clear(m) { gl.clear(m); },
        firn_gl_draw_arrays(m, f, c) { gl.drawArrays(m, f, c); },
        firn_gl_draw_arrays_instanced(m, f, c, n) { gl.drawArraysInstanced(m, f, c, n); },
        firn_gl_read_pixels(x, y, w, h, p) {
            const len = w * h * 4;
            if (isShared()) {
                const tmp = new Uint8Array(len);
                gl.readPixels(x, y, w, h, gl.RGBA, gl.UNSIGNED_BYTE, tmp);
                bytes(p, len).set(tmp);
            } else {
                gl.readPixels(x, y, w, h, gl.RGBA, gl.UNSIGNED_BYTE, bytes(p, len));
            }
        },
        firn_gl_delete(kind, id) {
            const o = O[id]; if (!o) return;
            [null, 'deleteTexture', 'deleteBuffer', 'deleteFramebuffer', 'deleteProgram', 'deleteShader', 'deleteVertexArray']
                .forEach((f, k) => { if (k === kind && f) gl[f](o); });
            O[id] = null;
        },
        firn_gl_get_error() { return gl ? gl.getError() : 0; },
        firn_gl_finish() { if (gl) gl.finish(); },
    });

    // The program and the font are asked for AT ONCE (they do not depend
    // on each other), and the program is compiled while it downloads when
    // the server says what it is (application/wasm) -- otherwise the old
    // way, whole, then compiled.
    const wasm = q.get('wasm') || firnTag.dataset.wasm || 'gallery9.wasm';
    // Fonts may be stored gzip'ed (tools/wasm/webfonts.py). The magic bytes
    // decide, not the name: a server that sends Content-Encoding: gzip has
    // already inflated the file.
    const fetchFont = async (url) => {
        const raw = await (await fetch(url)).arrayBuffer();
        const head = new Uint8Array(raw, 0, Math.min(2, raw.byteLength));
        if (head[0] !== 0x1f || head[1] !== 0x8b) return raw;
        const inflated = new Blob([raw]).stream().pipeThrough(new DecompressionStream('gzip'));
        return new Response(inflated).arrayBuffer();
    };
    const fontAsked = fetchFont(q.get('font') || firnTag.dataset.font || 'DejaVuSans.ttf');
    // More faces (a monospace one, a bold one): data-fonts="a.ttf,b.ttf",
    // handed over into slots 0, 1, ... before the main font (web_font_extra).
    // Separated by commas or blanks; a data: URL (it has a comma of its
    // own) is taken whole up to the next blank.
    const extraAsked = ((firnTag.dataset.fonts || '').match(/data:\S+|[^\s,]+/g) || [])
        .map(fetchFont);
    const assetAsked = ((firnTag.dataset.assets || '').match(/[^\s,]+/g) || [])
        .map((f) => fetch(f).then((r) => r.arrayBuffer()).then((b) => [f.split('/').pop(), new Uint8Array(b)]));
    const loadScript = (name) => new Promise((done) => {
        const tag = document.createElement('script');
        tag.src = new URL(name, firnTag.src || location.href).href;
        tag.onload = tag.onerror = () => done();
        document.head.appendChild(tag);
    });
    await Promise.all([loadScript('webaudio.js'), loadScript('webfaces.js'), loadScript('webfont.js')]);
    const audioNames = ['open', 'room', 'push', 'queued', 'pause', 'flush', 'close', 'state', 'mode', 'played', 'latency'];
    Object.assign(env, window.firnWebAudio
        ? window.firnWebAudio(() => mem, q.get('audio') === 'script')
        : Object.fromEntries(audioNames.map((n) => ['firn_web_audio_' + n, () => 0])));
    Object.assign(env, window.firnWebFont
        ? window.firnWebFont(() => mem)
        : { firn_web_text_probe: () => 0, firn_web_text_advance: () => 0, firn_web_text_pair: () => 0, firn_web_text_vmetrics: () => 0, firn_web_text_glyph: () => -1 });
    const facesUrl = new URL(q.get('faces') || firnTag.dataset.faces || 'pdffonts.pack', firnTag.src || location.href).href;
    Object.assign(env, window.firnWebFaces
        ? window.firnWebFaces(() => mem, facesUrl)
        : { firn_web_face_size: () => 0, firn_web_face_read: () => 0 });
    if (window.firnFacesPrefetch && firnTag.dataset.facesPrefetch === 'yes') window.firnFacesPrefetch();
    const wasmAsked = fetch(wasm);
    const resp = await wasmAsked;
    if (WebAssembly.compileStreaming && (resp.headers.get('Content-Type') || '').startsWith('application/wasm')) {
        compiledMod = await WebAssembly.compileStreaming(resp);
    } else {
        compiledMod = await WebAssembly.compile(await resp.arrayBuffer());
    }
    const memImp = WebAssembly.Module.imports(compiledMod).find((im) => im.kind === 'memory');
    if (memImp) {
        const secs = WebAssembly.Module.customSections(compiledMod, 'firn.memory');
        if (secs.length && secs[0].byteLength >= 12) {
            const dv = new DataView(secs[0]);
            const initial = dv.getUint32(0, true);
            const maximum = dv.getUint32(4, true);
            const shared = (dv.getUint32(8, true) & 1) !== 0;
            mem = new WebAssembly.Memory({ initial, maximum, shared });
        } else {
            mem = new WebAssembly.Memory({ initial: 256, maximum: 16384, shared: true });
        }
        if (memImp.module === 'env') env[memImp.name] = mem;
    }
    const instance = await WebAssembly.instantiate(compiledMod, { firn, env });
    x = instance.exports;
    if (!mem) mem = x.memory;
    window.firnExports = x; // for tests (a page's own exported stopwatch)
    onDemand = typeof x.firn_web_clock === 'function' && x.firn_web_clock() >= 2;
    if (assetAsked.length && typeof x.firn_web_asset === 'function') {
        for (const [name, f] of await Promise.all(assetAsked)) {
            const nb = new TextEncoder().encode(name);
            const np = x.firn_web_alloc(nb.length);
            bytes(np, nb.length).set(nb);
            const p = x.firn_web_alloc(f.length);
            bytes(p, f.length).set(f);
            if (!x.firn_web_asset(np, nb.length, p, f.length)) console.error(`firn: asset ${name} was refused`);
        }
    }
    try {
        x._start();
    } catch (e) {
        if (!(e instanceof Exit)) throw e;
        if (e.code !== 0) console.error(`firn: main ended with exit code ${e.code}`);
    }

    if (extraAsked.length && typeof x.firn_web_font_extra === 'function') {
        const extra = await Promise.all(extraAsked);
        extra.forEach((b, i) => {
            const f = new Uint8Array(b);
            const p = x.firn_web_alloc(f.length);
            bytes(p, f.length).set(f);
            if (!x.firn_web_font_extra(i, p, f.length)) console.error(`firn: extra font ${i} was refused`);
        });
    }
    // The font. A page has no files, so the host fetches it and hands the
    // octets over; the module keeps them.
    const font = new Uint8Array(await fontAsked);
    // the same face for the text field that lies over the painted one (its
    // letters are transparent, but where they stand decides where a finger
    // puts the caret and where the selection handles go)
    try { const ff = new FontFace('FirnText', font.slice(0).buffer); document.fonts.add(ff); ff.load().catch(() => {}); } catch (e) { /* no FontFace */ }
    const fp = x.firn_web_alloc(font.length);
    bytes(fp, font.length).set(font);
    if (!ev(x.firn_web_font(fp, font.length))) console.error('firn: the font was refused');
    if (typeof x.firn_web_font_backend === 'function') {
        let want = q.get('fontBackend') || firnTag.dataset.fontBackend || '';
        try { want = want || localStorage.getItem('firn.fontBackend') || ''; } catch (e) { /* no storage */ }
        window.firnFontBackend = want === 'platform' ? 'platform' : 'embedded';
        x.firn_web_font_backend(want === 'platform' ? 1 : 0);
    }

    // The size: CSS pixels, the device ratio in per mille, bit 0 = dark.
    const fixed = q.has('w') && q.has('h');
    const resize = () => {
        // The VISUAL viewport where there is one: on a phone it is what
        // is left above the on-screen keyboard.
        const vv = window.visualViewport;
        const w = fixed ? +q.get('w') : Math.round(vv ? vv.width : window.innerWidth);
        const h = fixed ? +q.get('h') : Math.round(vv ? vv.height : window.innerHeight);
        canvas.style.width = w + 'px';
        canvas.style.height = h + 'px';
        const dark = q.has('theme') ? q.get('theme') === 'dark' : matchMedia('(prefers-color-scheme: dark)').matches;
        ev(x.firn_web_resize(w, h, Math.round(devicePixelRatio * 1000), dark ? 1 : 0));
    };
    resize();
    addEventListener('resize', resize);
    if (window.visualViewport) visualViewport.addEventListener('resize', resize);
    // In the background or back: an event of its own on the stream path
    // (name "vis", data "0" hidden / "1" visible), sent at once when the
    // page starts hidden. A page that does not know the name ignores it.
    const vis = () => ev(x.firn_web_stream_event(...give('vis'), ...give(document.hidden ? '0' : '1')));
    document.addEventListener('visibilitychange', vis);
    if (document.hidden) vis();
    // Another tab of this origin changed the theme store (name "store", data
    // the key); the prefix is the one of lib/@web/fui/themeio/themeback.fi.
    addEventListener('storage', (e) => {
        if (!e.key || e.key.startsWith('fui.theme/')) ev(x.firn_web_stream_event(...give('store'), ...give(e.key || '')));
    });
    // The window's focus (name "focus", "0" lost / "1" back -- a caret
    // stops blinking) and the system's wish for less motion (name "motion",
    // "1" = prefers-reduced-motion), the same way; each sent at once when
    // it is not the ordinary state.
    // (Each asks for a frame: a caret that may blink again needs one.)
    const said = (n, v) => ev(x.firn_web_stream_event(...give(n), ...give(v)));
    addEventListener('blur', () => said('focus', '0'));
    addEventListener('focus', () => said('focus', '1'));
    // A page in a phone's custom tab or web view may start without the
    // window's focus and never get its 'focus' event: the text field that
    // takes the keyboard and a finger on the page say it as well.
    ta.addEventListener('focus', () => said('focus', '1'));
    if (!document.hasFocus()) said('focus', '0');
    const rm = matchMedia('(prefers-reduced-motion: reduce)');
    const motion = () => said('motion', rm.matches ? '1' : '0');
    if (rm.addEventListener) rm.addEventListener('change', motion);
    if (rm.matches) motion();

    // The events, as they come. Bit 8 of the buttons: a finger or a pen.
    // A module that has firn_web_pointer_ex gets what a PointerEvent has --
    // pointerId, type, isPrimary, timeStamp -- so a second finger is a second
    // pointer and not a second mouse; an older module gets the one pointer.
    // bit 9 = the middle button, bit 10 = the right one (lib/plat/hostev.fi MOD_MIDDLE, MOD_SECONDARY)
    // bits 11..14 = the modifier keys (lib/plat/hostev.fi KEY_MODS_AT), for Shift and Ctrl/Cmd+click
    const pressed = (e, button) => e.pointerType === 'mouse' && e.button === button && (e.type === 'pointerdown' || e.type === 'pointerup');
    const mods = (e) => (e.shiftKey ? 1 : 0) | (e.ctrlKey ? 2 : 0) | (e.altKey ? 4 : 0) | (e.metaKey ? 8 : 0);
    const at = (e) => [e.offsetX, e.offsetY, (e.buttons & 3) | (e.pointerType === 'mouse' ? 0 : 256)
        | (pressed(e, 1) ? 512 : 0) | (pressed(e, 2) ? 1024 : 0) | (mods(e) << 11)];
    const PTYPE = { mouse: 1, touch: 2, pen: 3 };
    const ptr = (kind, e) => x.firn_web_pointer_px
        ? x.firn_web_pointer_px(kind, ...at(e), e.pointerId, PTYPE[e.pointerType] || 1, e.isPrimary ? 1 : 0, e.timeStamp, e.pressure)
        : x.firn_web_pointer_ex
        ? x.firn_web_pointer_ex(kind, ...at(e), e.pointerId, PTYPE[e.pointerType] || 1, e.isPrimary ? 1 : 0, e.timeStamp)
        : x.firn_web_pointer(kind === 4 ? 2 : kind, ...at(e));
    // A page that handles touch itself (the module says so) must not be
    // panned or zoomed by the browser -- that would end every gesture with a
    // pointercancel.
    if (typeof x.firn_web_touch_own === 'function' && x.firn_web_touch_own()) canvas.style.touchAction = 'none';
    canvas.addEventListener('pointermove', (e) => ev(ptr(0, e)));
    canvas.addEventListener('pointerdown', (e) => {
        if (!document.hasFocus || document.hasFocus()) said('focus', '1');
        if (e.button === 1) e.preventDefault();
        if (e.pointerType !== 'mouse') fingerDown = true;
        canvas.setPointerCapture(e.pointerId);
        if (document.activeElement !== ta) canvas.focus({ preventScroll: true });
        ev(ptr(1, e));
    });
    canvas.addEventListener('pointerup', (e) => { ev(ptr(2, e)); if (e.pointerType !== 'mouse') releaseFinger(e); });
    // the canvas takes the focus in pointerdown itself; the browser's own focus move would blur the text field
    canvas.addEventListener('mousedown', (e) => e.preventDefault());
    canvas.addEventListener('auxclick', (e) => { if (e.button === 1) e.preventDefault(); });
    // the browser's own menu stays away only while the page shows one of its own
    canvas.addEventListener('contextmenu', (e) => {
        if (x.firn_web_context && ev(x.firn_web_context(e.offsetX, e.offsetY))) e.preventDefault();
    });
    canvas.addEventListener('pointercancel', (e) => { fingerDown = false; ev(ptr(4, e)); });
    canvas.addEventListener('pointerleave', (e) => ev(ptr(3, e)));
    // the wheel with the modifier keys (Ctrl is how a trackpad's pinch comes in)
    canvas.addEventListener('wheel', (e) => {
        e.preventDefault();
        ev(x.firn_web_wheel_ex ? x.firn_web_wheel_ex(e.deltaX, e.deltaY, e.deltaMode, mods(e)) : x.firn_web_wheel(e.deltaX, e.deltaY, e.deltaMode));
    }, { passive: false });
    const BROWSER_FKEYS = new Set(['F5', 'F11', 'F12']);
    const BROWSER_CTRL = new Set(['r', 'l', 'w', 't', 'Tab', 'PageUp', 'PageDown', '0', '-', '=', '+']);
    const BROWSER_CTRL_SHIFT = new Set(['i', 'j', 'c', 'k', 'r', 't', 'n', 'w']);
    const browserOwned = (e) => {
        if (BROWSER_FKEYS.has(e.key)) return true;
        if (!(e.ctrlKey || e.metaKey)) return false;
        const k = e.key.length === 1 ? e.key.toLowerCase() : e.key;
        return BROWSER_CTRL.has(k) || (e.shiftKey && BROWSER_CTRL_SHIFT.has(k));
    };
    const key = (down) => (e) => {
        if (e.isComposing || e.key === 'Process' || e.key === 'Unidentified') return;
        // The mirrored field edits itself (Backspace, the arrows, Home/End,
        // Ctrl+A/C/V/X/Z): only the keys that are no editing go to the page.
        if (((mirror && e.target === ta) || e.target.dataset.edits) && !PAGE_KEYS.has(e.key)) return;
        // Printable keys in the text field arrive as text (input below).
        if (e.target === ta && [...e.key].length === 1 && !e.ctrlKey && !e.metaKey) return;
        const k = utf8.encode(e.key).subarray(0, 255);
        const p = x.firn_web_scratch();
        bytes(p, k.length).set(k);
        if (ev(x.firn_web_key(down, p, k.length, mods(e))) && !browserOwned(e)) e.preventDefault();
    };
    for (const t of [canvas, ta]) { t.addEventListener('keydown', key(1)); t.addEventListener('keyup', key(0)); }

    // THE TEXT FIELD. Invisible, but real: a phone shows its keyboard for
    // it, an input method composes in it, paste lands in it. It holds one
    // marker character; what stands behind the marker is new text, a
    // marker that is gone was a Backspace.
    // Off the screen until the page places it over the field (firn_web_keyboard),
    // where the phone scrolls it into view. Clicks and taps pass through it to
    // the canvas (the page places the caret, sees Shift+click); only the
    // mirrored field takes them itself.
    Object.assign(ta.style, { position: 'fixed', opacity: 0, border: 0, padding: 0, resize: 'none',
        fontSize: '16px', background: 'transparent', color: 'transparent', caretColor: 'transparent',
        left: '-10000px', top: '0px', width: '1px', height: '1px', pointerEvents: 'none' });
    ta.setAttribute('autocapitalize', 'sentences'); ta.value = MARK;
    document.body.appendChild(ta);
    const flush = () => {
        const v = ta.value;
        if (!v.startsWith(MARK)) env.firn_web_key_name('Backspace');
        const t = v.split(MARK).join('');
        if (t) ev(x.firn_web_text(...give(t)));
        ta.value = MARK;
        ta.setSelectionRange(1, 1);
    };
    env.firn_web_key_name = (name) => {
        const k = utf8.encode(name), p = x.firn_web_scratch();
        bytes(p, k.length).set(k);
        ev(x.firn_web_key(1, p, k.length, 0));
    };
    ta.addEventListener('input', (e) => { if (mirror) editSend(); else if (!e.isComposing) flush(); });
    ta.addEventListener('compositionend', () => { if (mirror) { composing = false; compText = ''; editSend(); } else flush(); });


    // A program that has an accessibility tree offers it to screen readers (webaria.js).
    if (x.firn_web_aria_ready && x.firn_web_aria_ready()) {
        loadScript('webaria.js').then(() => window.firnWebAria && window.firnWebAria(
            { exports: x, canvas, field: ta, str, give, ev, onKey: (down) => key(down ? 1 : 0), loader: aria }));
    }

    // The first frame; every later one is asked for (THE FRAME CLOCK above).
    started = true;
    frame();
    // as a native window: the keys arrive at once, not only after a first Tab or click
    if (document.activeElement === document.body) canvas.focus({ preventScroll: true });
})().catch((e) => {
    console.error(e);
    document.body.dataset.error = String(e);
});
