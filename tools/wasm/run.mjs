// SPDX-License-Identifier: MPL-2.0
// tools/wasm/run.mjs -- runs a Firn program compiled with
// `--target=wasm32-browser` under node, the way a terminal runs the
// native one: standard output, standard error, standard input, exit code.
//
// WHY THIS FILE EXISTS. A WebAssembly module cannot run by itself; some
// host has to instantiate it and answer its imports. In the browser that
// host is demos/webdemo/firn.js. For the byte-for-byte comparison with the
// native programs (tools/wasm/run.sh) the host has to be a PROCESS -- one
// whose output a shell can capture and whose exit code it can read. This is
// that host, and it answers the same six imports (`firn.write`, `read`,
// `exit`, `clock_ns`, `random`, `sleep_ns`) with the same meaning. No Firn
// program logic lives here: every line below is plumbing between the module
// and the operating system.
//
//     node tools/wasm/run.mjs prog.wasm < input > output; echo $?
import fs from 'node:fs';
import crypto from 'node:crypto';
import { Worker } from 'node:worker_threads';
import { Exit, endProgram, newExitCell, untilProgramEnds } from './program_exit.mjs';
import { servicesHost } from './services_host.mjs';

const file = process.argv[2];
if (!file) {
    process.stderr.write('usage: node run.mjs prog.wasm\n');
    process.exit(2);
}

let memory = null;
let compiledMod = null;
const activeWorkers = new Set();
const bytes = (p, n) => new Uint8Array(memory.buffer, p >>> 0, n >>> 0);
const isShared = () => typeof SharedArrayBuffer !== 'undefined' && memory && memory.buffer instanceof SharedArrayBuffer;
const t0 = process.hrtime.bigint();
const sleeper = new Int32Array(new SharedArrayBuffer(4));
const exitCell = newExitCell();

// Reads the memory import descriptor from section 2 of a WASM binary so hosts
// can allocate shared linear memory with the exact initial/maximum page bounds.
function inspectImportedMemory(buf) {
    let pos = 8;
    const uleb = () => {
        let v = 0, shift = 0;
        for (;;) {
            const b = buf[pos++];
            v |= (b & 0x7f) << shift;
            if ((b & 0x80) === 0) return v >>> 0;
            shift += 7;
        }
    };
    const str = () => {
        const n = uleb();
        const s = buf.subarray(pos, pos + n).toString('utf8');
        pos += n;
        return s;
    };
    while (pos < buf.length) {
        const id = buf[pos++];
        const sz = uleb();
        const end = pos + sz;
        if (id === 2) {
            const count = uleb();
            for (let i = 0; i < count; i++) {
                const modName = str();
                const fieldName = str();
                const kind = buf[pos++];
                if (kind === 0) {
                    uleb(); // func type index
                } else if (kind === 1) {
                    pos++; // elem type
                    const fl = buf[pos++]; uleb(); if (fl & 1) uleb();
                } else if (kind === 2) {
                    const fl = buf[pos++];
                    const initial = uleb();
                    const maximum = (fl & 1) ? uleb() : undefined;
                    const shared = (fl & 2) !== 0;
                    return { module: modName, name: fieldName, initial, maximum, shared };
                } else if (kind === 3) {
                    pos += 2; // valtype + mutability
                }
            }
            return null;
        }
        pos = end;
    }
    return null;
}

const firn = {
    // write(fd, buf, len) -> octets written or -errno
    write(fd, p, n) {
        if (fd !== 1 && fd !== 2) return -9; // EBADF
        let done = 0;
        const b = isShared() ? bytes(p, n).slice() : bytes(p, n);
        while (done < b.length) {
            try {
                done += fs.writeSync(fd, b, done, b.length - done);
            } catch (e) {
                if (e.code === 'EAGAIN') continue;
                return done > 0 ? done : -5; // EIO
            }
        }
        return done;
    },
    // read(fd, buf, len) -> octets read, 0 at the end, or -errno
    read(fd, p, n) {
        if (fd !== 0) return -9;
        const dst = isShared() ? new Uint8Array(n >>> 0) : bytes(p, n);
        for (;;) {
            try {
                const k = fs.readSync(0, dst, 0, n, null);
                if (k > 0 && isShared()) bytes(p, k).set(dst.subarray(0, k));
                return k;
            } catch (e) {
                if (e.code === 'EAGAIN') continue;
                if (e.code === 'EOF') return 0;
                return -5;
            }
        }
    },
    exit(code) {
        endProgram(exitCell, code);
    },
    // clock_ns(clock) -> nanoseconds. CLOCK_REALTIME (0) is the wall clock;
    // every other clock (monotonic, process and thread CPU time) is the
    // monotonic clock of the host -- a page has no CPU time of its own.
    clock_ns(clk) {
        if (clk === 0) return BigInt(Date.now()) * 1000000n;
        return process.hrtime.bigint() - t0 + 1n;
    },
    random(p, n) {
        if (isShared()) {
            const tmp = new Uint8Array(n >>> 0);
            crypto.randomFillSync(tmp);
            bytes(p, n).set(tmp);
        } else {
            crypto.randomFillSync(bytes(p, n));
        }
        return n;
    },
    sleep_ns(ns) {
        const ms = Number(ns / 1000000n);
        if (ms > 0) Atomics.wait(sleeper, 0, 0, ms);
        return 0;
    },
    // thread_spawn(arg, stack_top, ctid) -> >0 on success, -errno on failure
    thread_spawn(arg, stackTop, ctid) {
        if (!compiledMod || !memory) return -11;
        try {
            const w = new Worker(new URL('./thread_worker.mjs', import.meta.url), {
                workerData: {
                    mod: compiledMod,
                    memory,
                    arg: arg >>> 0,
                    stackTop: stackTop >>> 0,
                    ctid: ctid >>> 0,
                    t0Ns: t0.toString(),
                    exitCell,
                },
            });
            activeWorkers.add(w);
            w.on('exit', () => activeWorkers.delete(w));
            w.unref();
            return 1;
        } catch (e) {
            return -11;
        }
    },
};

const facePackUrl = new URL('../../demos/webdemo/pdffonts.pack', import.meta.url);
function faceHost() {
    let pack = null;
    try {
        const bytes = fs.readFileSync(facePackUrl);
        const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
        const count = view.getUint32(0, true);
        const offs = [];
        for (let i = 0; i <= count; i++) offs.push(view.getUint32(4 + i * 4, true));
        pack = { count, offs, base: 4 + (count + 1) * 4, bytes };
    } catch (e) {
        pack = null;
    }
    const span = (i) => (pack && i < pack.count ? pack.offs[i + 1] - pack.offs[i] : 0);
    return {
        firn_web_face_size: (i) => span(i),
        firn_web_face_read: (i, p, n) => {
            if (span(i) !== n) return 0;
            const from = pack.base + pack.offs[i];
            new Uint8Array(memory.buffer, p, n).set(pack.bytes.subarray(from, from + n));
            return n;
        },
    };
}

let code = 0;
try {
    const raw = fs.readFileSync(file);
    const memImp = inspectImportedMemory(raw);
    const envBase = { ...faceHost(), ...servicesHost(() => memory) };
    if (memImp) {
        const desc = { initial: memImp.initial };
        if (memImp.maximum !== undefined) desc.maximum = memImp.maximum;
        if (memImp.shared) desc.shared = true;
        memory = new WebAssembly.Memory(desc);
        if (memImp.module === 'env') envBase[memImp.name] = memory;
    }
    compiledMod = await WebAssembly.compile(raw);
    const instance = await WebAssembly.instantiate(compiledMod, {
        firn: untilProgramEnds(exitCell, firn),
        env: new Proxy(envBase, {
            get(target, name) {
                if (name in target) return target[name];
                return () => {
                    throw new Error(`the program imports env.${String(name)}, which this host does not provide`);
                };
            },
        }),
    });
    if (!memory) memory = instance.exports.memory;
    instance.exports._start();
} catch (e) {
    if (e instanceof Exit) {
        code = e.code;
    } else {
        process.stderr.write(`wasm: ${e && e.stack ? e.stack : e}\n`);
        code = 134;
    }
} finally {
    for (const w of activeWorkers) w.terminate();
}
process.exitCode = code & 0xff;
