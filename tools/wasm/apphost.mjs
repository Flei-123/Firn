// SPDX-License-Identifier: MPL-2.0
// tools/wasm/apphost.mjs -- runs an fUi app (`--target=wasm32-browser`) headless under node and writes the last
// presented frame as a PPM: the same job as `wasmhost --headless --dump-ppm` on OrientOS, with the SAME input script.
//
//     node apphost.mjs app.wasm --font=f.ttf --size=360x320 --input='click:40,30;text:hi;key:Enter' --ppm=out.ppm
//         [--data-dir=dir]   persistent storage: key `k` is the file <dir>/kv/k (like wasmhost's per-app kv folder)
//         [--scale=150] [--theme=light|dark] [--lang=de]   as wasmhost; --size is in design points, the frame in pixels
//
// Input script (identical in wasmhost `--input=`): commands separated by ';', one frame after each:
//     click:x,y   pointer move+down+up      text:abc   committed text      key:Enter   key down+up      frame
// Only imports of tools/wasm/app_abi_imports.txt are provided: an app that needs more fails to link here, which is the
// point -- what runs here runs in the browser (demos/webdemo/firn.js) and in wasmhost.
import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import { servicesHost } from './services_host.mjs';

const FRAME_STEP_MS = 16;
const DPR_MILLI = 1000;
const PERCENT_TO_MILLI = 10;
const RESIZE_DARK = 1;
const SIZE_DEFAULT = '420x620';

function parseArgs(argv) {
    const o = { wasm: argv[2], opts: {} };
    for (const a of argv.slice(3)) {
        const m = /^--([a-z-]+)=(.*)$/.exec(a);
        if (!m) throw new Error(`bad argument ${a}`);
        o.opts[m[1]] = m[2];
    }
    return o;
}

function fileStore(dir) {
    const kv = path.join(dir, 'kv');
    fs.mkdirSync(kv, { recursive: true });
    return {
        get: (k) => (fs.existsSync(path.join(kv, k)) ? fs.readFileSync(path.join(kv, k)) : null),
        set: (k, v) => fs.writeFileSync(path.join(kv, k), v),
    };
}

function main() {
    const { wasm, opts } = parseArgs(process.argv);
    if (!wasm || !opts.ppm) throw new Error('usage: apphost.mjs app.wasm --ppm=out.ppm [--font= --size= --input= --data-dir=]');
    const [cw, ch] = (opts.size || SIZE_DEFAULT).split('x').map(Number);
    let memory = null;
    const view = (p, n) => new Uint8Array(memory.buffer, p >>> 0, n >>> 0);
    let frame = null;
    const present = (px, w, h) => { frame = { w, h, rgba: view(px, w * h * 4).slice() }; };
    const store = opts['data-dir'] ? fileStore(opts['data-dir']) : null;
    const services = servicesHost(() => memory);
    const env = {
        ...services,
        firn_web_present: present,
        firn_web_present_rect: (px, w, h) => present(px, w, h),
        firn_web_wake() {},
        firn_web_cursor() {},
        firn_web_keyboard() {},
        firn_web_location: () => 0,
        firn_web_lang: (p, cap) => {
            const b = new TextEncoder().encode(opts.lang || 'en');
            const n = Math.min(b.length, cap);
            view(p, n).set(b.subarray(0, n));
            return n;
        },
        firn_web_tz: () => 0,
    };
    if (store) {
        env.firn_web_store_get = (kp, kn, p, cap) => {
            const v = store.get(Buffer.from(view(kp, kn)).toString());
            if (!v) return 0;
            const n = Math.min(v.length, cap);
            view(p, n).set(v.subarray(0, n));
            return n;
        };
        env.firn_web_store_set = (kp, kn, p, n) => store.set(Buffer.from(view(kp, kn)).toString(), Buffer.from(view(p, n)));
    }
    const t0 = process.hrtime.bigint();
    const firn = {
        write: (fd, p, n) => { fs.writeSync(fd === 2 ? 2 : 1, view(p, n)); return n; },
        read: () => 0,
        exit(code) { throw Object.assign(new Error('exit'), { exitCode: code }); },
        clock_ns: () => process.hrtime.bigint() - t0,
        random: (p, n) => { crypto.randomFillSync(view(p, n)); return n; },
        sleep_ns: () => 0,
    };
    const module = new WebAssembly.Module(fs.readFileSync(wasm));
    const instance = new WebAssembly.Instance(module, { firn, env });
    memory = instance.exports.memory;
    const x = instance.exports;
    // Two ways into the module: firn_web_text/_font take ownership of firn_web_alloc octets (and may free them);
    // key names go through the scratch buffer, which the module must never free.
    const give = (bytes) => { const p = x.firn_web_alloc(bytes.length); view(p, bytes.length).set(bytes); return p; };
    const lend = (bytes) => { const p = x.firn_web_scratch(); view(p, bytes.length).set(bytes); return p; };
    // A page app's main() ends in exit(0) once the window is set up; the instance stays alive for the event exports.
    try { x._start(); } catch (e) { if (e.exitCode !== 0) throw e; }
    if (opts.font) {
        const ttf = fs.readFileSync(opts.font);
        x.firn_web_font(give(ttf), ttf.length);
    }
    const dpr = opts.scale ? Number(opts.scale) * PERCENT_TO_MILLI : DPR_MILLI;
    x.firn_web_resize(cw, ch, dpr, opts.theme === 'dark' ? RESIZE_DARK : 0);
    x.firn_web_frame(0);
    let now = 0;
    const tick = () => { now += FRAME_STEP_MS; x.firn_web_frame(now); };
    const enc = new TextEncoder();
    for (const cmd of (opts.input || '').split(';').filter(Boolean)) {
        const [name, arg = ''] = [cmd.slice(0, cmd.indexOf(':') < 0 ? cmd.length : cmd.indexOf(':')), cmd.slice(cmd.indexOf(':') + 1)];
        if (name === 'click') {
            const [px, py] = arg.split(',').map(Number);
            x.firn_web_pointer(0, px, py, 0); x.firn_web_pointer(1, px, py, 1); x.firn_web_pointer(2, px, py, 0);
        } else if (name === 'text') {
            const b = enc.encode(arg);
            if (b.length) x.firn_web_text(give(b), b.length);
        } else if (name === 'key') {
            const b = enc.encode(arg); const p = lend(b);
            x.firn_web_key(1, p, b.length, 0); x.firn_web_key(0, p, b.length, 0);
        } else if (name !== 'frame') {
            throw new Error(`bad input command ${cmd}`);
        }
        tick();
    }
    if (!frame) throw new Error('the app presented no frame');
    const out = Buffer.alloc(frame.w * frame.h * 3);
    for (let i = 0; i < frame.w * frame.h; i++) {
        out[i * 3] = frame.rgba[i * 4]; out[i * 3 + 1] = frame.rgba[i * 4 + 1]; out[i * 3 + 2] = frame.rgba[i * 4 + 2];
    }
    const ppm = Buffer.concat([Buffer.from(`P6\n${frame.w} ${frame.h}\n255\n`), out]);
    fs.writeFileSync(opts.ppm, ppm);
    console.log(`apphost: ppm sha256=${crypto.createHash('sha256').update(ppm).digest('hex')} ${frame.w}x${frame.h}`);
}

try {
    main();
} catch (e) {
    console.error(`apphost: ${e.exitCode === undefined ? e.stack || e : "app exited with code " + e.exitCode}`);
    process.exitCode = 1;
}
