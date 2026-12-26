// SPDX-License-Identifier: MPL-2.0
// tools/wasm/thread_worker.mjs -- Node worker_threads host for one Firn WASM
// thread spawned by `firn.thread_spawn(arg, stack_top, ctid)`.
import fs from 'node:fs';
import crypto from 'node:crypto';
import { Worker, workerData } from 'node:worker_threads';
import { Exit, endProgram, untilProgramEnds } from './program_exit.mjs';

const { mod, memory, arg, stackTop, ctid, t0Ns, exitCell } = workerData;
const t0 = BigInt(t0Ns);
const sleeper = new Int32Array(new SharedArrayBuffer(4));

const bytesCopy = (p, n) => new Uint8Array(memory.buffer, p >>> 0, n >>> 0).slice();

const firn = {
    write(fd, p, n) {
        if (fd !== 1 && fd !== 2) return -9;
        let done = 0;
        const b = bytesCopy(p, n);
        while (done < b.length) {
            try {
                done += fs.writeSync(fd, b, done, b.length - done);
            } catch (e) {
                if (e.code === 'EAGAIN') continue;
                return done > 0 ? done : -5;
            }
        }
        return done;
    },
    read(fd, p, n) {
        if (fd !== 0) return -9;
        const tmp = new Uint8Array(n >>> 0);
        for (;;) {
            try {
                const k = fs.readSync(0, tmp, 0, tmp.length, null);
                if (k > 0) new Uint8Array(memory.buffer, p >>> 0, k).set(tmp.subarray(0, k));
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
    clock_ns(clk) {
        if (clk === 0) return BigInt(Date.now()) * 1000000n;
        return process.hrtime.bigint() - t0 + 1n;
    },
    random(p, n) {
        const tmp = new Uint8Array(n >>> 0);
        crypto.randomFillSync(tmp);
        new Uint8Array(memory.buffer, p >>> 0, n >>> 0).set(tmp);
        return n;
    },
    sleep_ns(ns) {
        const ms = Number(ns / 1000000n);
        if (ms > 0) Atomics.wait(sleeper, 0, 0, ms);
        return 0;
    },
    thread_spawn(childArg, childStack, childCtid) {
        try {
            const w = new Worker(new URL('./thread_worker.mjs', import.meta.url), {
                workerData: {
                    mod,
                    memory,
                    arg: childArg >>> 0,
                    stackTop: childStack >>> 0,
                    ctid: childCtid >>> 0,
                    t0Ns: t0.toString(),
                    exitCell,
                },
            });
            w.unref();
            return 1;
        } catch (e) {
            return -11;
        }
    },
};

const env = new Proxy({ memory }, {
    get(target, name) {
        if (name in target) return target[name];
        return () => {
            throw new Error(`worker thread imports env.${String(name)}, which this host does not provide`);
        };
    },
});

try {
    const instance = new WebAssembly.Instance(mod, { firn: untilProgramEnds(exitCell, firn), env });
    instance.exports.__thread_start_wasm(arg >>> 0, stackTop >>> 0, ctid >>> 0);
} catch (e) {
    if (!(e instanceof Exit)) {
        process.stderr.write(`wasm worker: ${e && e.stack ? e.stack : e}\n`);
    }
    // Safety net: clear *ctid and wake any joiner if the worker trapped before
    // reaching the epilogue of `__thread_start_wasm`.
    if (ctid) {
        const i32 = new Int32Array(memory.buffer);
        Atomics.store(i32, (ctid >>> 0) >>> 2, 0);
        Atomics.notify(i32, (ctid >>> 0) >>> 2, 0x7fffffff);
    }
}
