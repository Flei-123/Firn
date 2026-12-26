// SPDX-License-Identifier: MPL-2.0
// tools/wasm/program_exit.mjs -- `firn.exit` of a module with threads: the first thread that calls
// it ends the whole program (exit_group), whichever thread that is. A Node worker cannot end the
// process, so the threads share one cell: 0 while the program runs, exit code + 1 once it ended.

// `exit` unwinds the WebAssembly stack by throwing this; nothing else throws it.
export class Exit {
    constructor(code) { this.code = code; }
}

export const newExitCell = () => new Int32Array(new SharedArrayBuffer(4));

export function endProgram(cell, code) {
    Atomics.compareExchange(cell, 0, 0, (code & 0xff) + 1);
    throw new Exit(Atomics.load(cell, 0) - 1);
}

// After another thread ended the program, the next host call of this thread ends it too.
export function untilProgramEnds(cell, host) {
    const guard = (call) => (...args) => {
        const ended = Atomics.load(cell, 0);
        if (ended) throw new Exit(ended - 1);
        return call(...args);
    };
    return Object.fromEntries(Object.entries(host).map(([name, call]) => [name, guard(call)]));
}
