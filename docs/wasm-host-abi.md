# Firn WebAssembly Host ABI (`wasm32-browser`)

This document is the binding host contract for `.wasm` modules compiled with
`firnc --target=wasm32-browser`. Every compliant host — browser loaders
(`demos/webdemo/firn.js`), the Node CLI harness (`tools/wasm/run.mjs`), and
OrientOS `wasm-host` — must speak the exact same imports, exports, memory
layout, and threading semantics specified here so that one `.wasm` binary runs
unmodified in both browsers and OrientOS.

**App ABI list.** The imports an fUi app may use are listed once, in `tools/wasm/app_abi_imports.txt` (tiers `core`, `ext`, `gpu`). `tools/wasm/abicheck.sh` fails when an example app imports something outside `core`, and the Osum gate `tools/wasmhost/abi.sh` fails when `/bin/wasmhost` does not bind a listed name.

---

## 1. Module & Memory Model

### 1.1 Single-threaded modules (default when no threads are used)
- Memory 0 is defined internally (section 5) with no maximum (`(memory min)`),
  unshared, and exported as `"memory"`.
- Data segments (section 11) are active (`0x00`).
- Entry point: exported `"_start": () -> ()`.

### 1.2 Threaded modules (`--wasm-threads`, or automatic on thread usage)
Triggered by `--wasm-threads` / `--wasm-threads=on`, or automatically under the
default `--wasm-threads=auto` when reachable code uses `Op::ThreadSpawn`
(`__thread_start`) or `arch_prctl` (158). Disabled explicitly with
`--wasm-threads=off`. Maximum shared memory size is configured with
`--wasm-max-memory=<MiB>` (default `1024` MiB = `16384` pages; range `1..=4096`
MiB).

- **Imported shared memory:** Memory 0 is imported in section 2 as
  `(import "env" "memory" (memory <min> <max> shared))` (limits flag `0x03`,
  kind `0x02`) and re-exported as `"memory"`. Section 5 is omitted.
- **Custom section `"firn.memory"`:** 12 bytes, three little-endian `u32`
  values `[initial_pages, max_pages, flags]` (`flags & 1 == 1` means shared).
  Hosts using streaming compilation (`WebAssembly.compileStreaming`) read this
  section via `WebAssembly.Module.customSections(mod, "firn.memory")` without
  re-fetching bytes; binary hosts may read either section 2 or `"firn.memory"`.
- **Passive data segments:** Data segments are passive (`0x01`) with a matching
  DataCount section (section 12) before Code (section 10). `_start()` performs
  one-time atomic `memory.init` + `data.drop` guarded by an atomic CAS word in
  linear memory so worker instantiation never overwrites live shared state.
- **Atomics:** Emits standard WebAssembly `0xFE` atomic instructions
  (`i32/i64.atomic.load/store/rmw/cmpxchg`, `atomic.fence`,
  `memory.atomic.wait32`, `memory.atomic.notify`).
- **SharedArrayBuffer host view rule:** On shared memories, hosts must not pass
  `SharedArrayBuffer`-backed views directly to Web APIs that reject shared
  buffers (`TextDecoder.decode`, `crypto.getRandomValues`, `new ImageData`,
  WebGL `readPixels` / uploads on strict engines); copy into a temporary
  unshared buffer when `memory.buffer instanceof SharedArrayBuffer`.

### 1.3 Module Exports (Core & Threading)

| Export | Wasm Signature | Presence | Purpose |
|---|---|---|---|
| `memory` | `memory` | Always | Linear memory 0 (defined or re-exported import) |
| `_start` | `() -> ()` | Always | Main entry: one-time data init (if threaded), `gc_init`, `main`, `firn.exit` |
| `__thread_start_wasm` | `(i32, i32, i32) -> ()` | When `firn.thread_spawn` is imported | Worker entry `(arg, stack_top, ctid)` |

All pointers crossing the ABI are 32-bit byte offsets into linear memory 0
(`u32` in Firn / `i32` in Wasm). Every UTF-8 text or byte slice crosses as
`(ptr: i32, len: i32)` without NUL termination unless noted.

---

## 2. Core Runtime Imports (`module "firn"`)

Always imported by every `wasm32-browser` module (indices `0..5`):

| Name | Wasm Signature | Semantics |
|---|---|---|
| `write` | `(fd: i32, ptr: i32, len: i32) -> i32` | Write UTF-8/bytes to `fd` (`1`=stdout, `2`=stderr). Returns bytes written or `-errno` (`-9` EBADF, `-5` EIO). |
| `read` | `(fd: i32, ptr: i32, len: i32) -> i32` | Read from `fd` (`0`=stdin). Returns bytes read, `0` on EOF, or `-errno`. Browser pages return `0`. |
| `exit` | `(code: i32) -> ()` | Terminate execution with process exit code `code & 0xff`. Must not return to Wasm (unwind/trap/exit). |
| `clock_ns` | `(clk: i32) -> i64` | Nanoseconds. `clk == 0` (`CLOCK_REALTIME`): Unix epoch ns; any other `clk`: monotonic ns (> 0). |
| `random` | `(ptr: i32, len: i32) -> i32` | Fill `[ptr, ptr+len)` with CSPRNG bytes. Returns `len` or `-errno`. |
| `sleep_ns` | `(ns: i64) -> i32` | Sleep for `ns` nanoseconds. Returns `0`. |

Imported additionally when the module uses threads (`Op::ThreadSpawn`):

| Name | Wasm Signature | Semantics |
|---|---|---|
| `thread_spawn` | `(arg: i32, stack_top: i32, ctid: i32) -> i32` | Spawn a new concurrent thread sharing memory 0. Returns `> 0` on success, `<= 0` (`-errno`, e.g. `-11` EAGAIN) on failure. |

### 2.1 Thread Spawn & Join Contract (`firn.thread_spawn` / `__thread_start_wasm`)
1. Before calling `firn.thread_spawn(arg, stack_top, ctid)`, the module's
   `__firn_thread_spawn` runtime atomically assigns a unique non-zero `tid`
   (`>= 2`; main thread is `1`) and stores it to `*(u32*)ctid` with
   `i32.atomic.store` + `atomic.fence` (matching Linux `CLONE_PARENT_SETTID`).
2. The host starts a new thread:
   - **Browser:** Web Worker (`Worker`) receiving the compiled `WebAssembly.Module`
     and shared `WebAssembly.Memory` (requires COOP/COEP cross-origin isolation).
   - **Node (`run.mjs`):** `node:worker_threads` `Worker`.
   - **OrientOS (`wasm-host`):** Native OS thread sharing the linear memory
     instance.
3. On the new thread, the host instantiates the **same** compiled module with
   the **same** shared `env.memory` and core `firn.*` imports (never calling
   `_start`), then calls `instance.exports.__thread_start_wasm(arg, stack_top, ctid)`.
4. `__thread_start_wasm` sets per-instance TLS globals (`__sp = stack_top`,
   `__tid = atomic_load(ctid)`, `__tp = 0`), runs `__thread_entry(arg)`, then
   executes `atomic.fence`, `i32.atomic.store(ctid, 0)`, and
   `memory.atomic.notify(ctid, 0x7fffffff)` (matching Linux
   `CLONE_CHILD_CLEARTID`).
5. **Host safety net:** If `__thread_start_wasm` traps abnormally before its
   epilogue, the host should store `0` to `*(u32*)ctid` atomically and notify
   `ctid` so a joining parent in `thread_wait` cannot deadlock.
   `firn.exit(code)` ends the whole program from any thread (a panic in a thread
   exits with 101); the host must not let the other threads run on.
6. **Main-thread wait note:** Browser window main threads forbid blocking
   `Atomics.wait` / `memory.atomic.wait32`. Browser apps that blockingly join
   workers should run their coordinator in a worker or poll/yield; OrientOS
   `wasm-host` and Node allow `memory.atomic.wait32` on all threads.

---

## 3. Canvas, Frame Clock & Input (`module "env"`, `lib/plat/web.fi`)

Modules import only the `env.*` functions they actually call.

### 3.1 Host Imports (Window / Canvas / IME / Cursor)

| Import (`env.*`) | Wasm Signature | Semantics |
|---|---|---|
| `firn_web_present` | `(px: i32, w: i32, h: i32) -> ()` | Present full `w x h` RGBA8888 software framebuffer at `px` (`w * h * 4` bytes). |
| `firn_web_present_rect` | `(px: i32, w: i32, h: i32, rx: i32, ry: i32, rw: i32, rh: i32) -> ()` | Present dirty rectangle `(rx, ry, rw, rh)` of `w x h` RGBA8888 buffer at `px`. Falls back to full present if surface size changed. |
| `firn_web_wake` | `(ms: f64) -> ()` | Schedule `firn_web_frame` after `ms` milliseconds (earliest pending timer wins). |
| `firn_web_cursor` | `(kind: i32) -> ()` | Set cursor: `0` default, `1` pointer, `2` text, `3` grab, `4` grabbing, `5` zoom-in, `6` crosshair, `7` wait, `8` ew-resize, `9` ns-resize, `10` move, `11` not-allowed, `12` copy. |
| `firn_web_keyboard` | `(show: i32, x: f64, y: f64, w: f64, h: f64) -> ()` | Show/hide soft keyboard / IME anchor rectangle in CSS pixels. |
| `firn_web_edit_mode` | `(on: i32, font: f64, line: f64, left: f64, top: f64, right: f64) -> ()` | Enable/disable host-mirrored text input overlay for native IME/selection. |
| `firn_web_edit_set` | `(p: i32, n: i32, cur: i32, anc: i32, scroll: f64) -> ()` | Sync UTF-8 text `[p, p+n)`, caret/anchor byte offsets, and scroll position to host input mirror. |
| `firn_web_edit_wrap` | `(on: i32) -> ()` | Toggle line wrapping on the host text input mirror (`0` nowrap, `1` wrap). |

### 3.2 Module Exports Called by the Host (`#[export_c]` in `lib/plat/web.fi`)

Every event callback returns `u32` (`1` = requests a frame / event handled,
`0` = idle; `firn_web_frame` returns bitmask `FRAME_PAINTED=1 | FRAME_AGAIN=2`).

| Export | Wasm Signature | Semantics |
|---|---|---|
| `firn_web_alloc` | `(n: i32) -> i32` | Allocate `n` bytes in linear memory for host-to-guest byte transfer. Exports that take such a block (font, text, edit, …) own it from then on. |
| `firn_web_scratch` | `() -> i32` | Return address of 256-byte scratch buffer. For key names only: the module never frees it. |
| `firn_web_clock` | `() -> i32` | Optional; returns `2` to opt into on-demand frame scheduling (`FRAME_AGAIN` + `firn_web_wake`). |
| `firn_web_touch_own` | `() -> i32` | Optional; returns `1` if the module handles touch gestures itself (`touch-action: none`). |
| `firn_web_font` | `(p: i32, n: i32) -> i32` | Supply primary TTF/OTF font bytes; returns `1` on success. |
| `firn_web_font_extra` | `(slot: i32, p: i32, n: i32) -> i32` | Optional; supply extra font slot (`0..7`). |
| `firn_web_asset` | `(np: i32, nn: i32, p: i32, n: i32) -> i32` | Optional; supply named asset before `_start` / font load. |
| `firn_web_resize` | `(cw: i32, ch: i32, dpr: i32, flags: i32) -> i32` | Surface size in logical px, scale in per-mille (`1000` = 1x, `2000` = 2x), `flags & 1` = dark mode. |
| `firn_web_frame` | `(ms: f64) -> i32` | Tick & render frame at host timestamp `ms`. Returns `FRAME_PAINTED (1) | FRAME_AGAIN (2)`. |
| `firn_web_pointer` | `(kind: i32, x: f64, y: f64, buttons: i32) -> i32` | Legacy single-pointer event (`kind`: `0` move, `1` down, `2` up, `3` leave). |
| `firn_web_pointer_ex` | `(kind: i32, x: f64, y: f64, buttons: i32, pid: i32, ptype: i32, primary: i32, ms: f64) -> i32` | Multi-pointer (`kind=4` cancel; `ptype`: `1` mouse, `2` touch, `3` pen; `buttons`: bits 0-1 L/R, bit 8 non-mouse, bit 9 middle, bit 10 a press/release of the right button). |
| `firn_web_pointer_px` | `(kind: i32, x: f64, y: f64, buttons: i32, pid: i32, ptype: i32, primary: i32, ms: f64, pressure: f64) -> i32` | Preferred pointer callback adding normalized pen/touch `pressure` (`0.0..1.0`). |
| `firn_web_context` | `(x: f64, y: f64) -> i32` | The browser's `contextmenu`: `1` = the app shows a menu of its own, call `preventDefault`. |
| `firn_web_wheel` | `(dx: f64, dy: f64, mode: i32) -> i32` | Scroll wheel (`mode`: `0` pixel, `1` line, `2` page). |
| `firn_web_wheel_ex` | `(dx: f64, dy: f64, mode: i32, mods: i32) -> i32` | Preferred scroll wheel with modifier bitmask (`1` Shift, `2` Ctrl, `4` Alt, `8` Meta). |
| `firn_web_key` | `(down: i32, p: i32, n: i32, mods: i32) -> i32` | Key event (`down`: `1`/`0`, W3C `KeyboardEvent.key` UTF-8 at `[p, p+n)`). |
| `firn_web_text` | `(p: i32, n: i32) -> i32` | Committed UTF-8 text input. `p` must come from `firn_web_alloc`; the module frees it. Passing the scratch buffer corrupts the module's heap. |
| `firn_web_edit` | `(p: i32, n: i32, cur: i32, anc: i32, ca: i32, cb: i32) -> i32` | Full state update from mirrored host text field (including IME composition range `[ca, cb)`). |
| `firn_web_gl_restored` | `() -> i32` | Notify guest that all GPU objects were lost and the GL context has been recreated. |

---

## 4. GPU Bridge (`env.firn_gl_*`, `lib/plat/webgl.fi` & `lib/plat/webgpu.fi`)

Used by `lib/fui/gpu.fi` when an app enables GPU rendering (`webgpu.web_gpu_enable()`
+ `web.web_use_gpu(true)`). Maps 1:1 to OpenGL ES 3.0 / WebGL 2.0 calls so
browsers back it with WebGL2 and OrientOS `wasm-host` backs it with native
GLES3/OpenGL without any rendering logic in the host.

### 4.1 Invariants Required of Every GPU Host
- **Opaque handle table:** Every created object (`program`, `uniform_location`,
  `buffer`, `vertex_array`, `texture`, `framebuffer`) is returned as a
  non-zero `u32` handle (`>= 1`). **`0` always means null / not found / default
  framebuffer (for `bind_framebuffer`) / no-op (for uniform setters).**
  > **OrientOS `wasm-host` note:** Native GL uniform locations can be `0` (valid)
  > or `-1` (not found). Map them through a host handle table where `0` is
  > reserved for "not found", matching `demos/webdemo/firn.js`!
- **Pixel unpack state:** `firn_gl_tex_image_2d` sets `GL_UNPACK_ALIGNMENT = 1`.
  `firn_gl_tex_sub_image_2d` sets `GL_UNPACK_ALIGNMENT = 1`, sets
  `GL_UNPACK_ROW_LENGTH = rl`, uploads, and restores `GL_UNPACK_ROW_LENGTH = 0`.
- **Frame presentation:** `fui/gpu.fi` blits the finished frame to default
  framebuffer `0` via `firn_gl_blit_framebuffer`. Hosts swap/present the window
  surface when `DRAW_FRAMEBUFFER_BINDING == 0` on `firn_gl_blit_framebuffer`
  (or at the end of `firn_web_frame`).
- **Delete kind codes (`firn_gl_delete(kind, id)`):**
  `1` = texture, `2` = buffer, `3` = framebuffer, `4` = program, `5` = shader,
  `6` = vertex array (`lib/paint/gl.fi` `GLK_*`). Deleting `id == 0` or an
  already-deleted handle is a no-op.
- **Shader compilation (`firn_gl_program`):** Compiles GLSL ES 3.00 vertex +
  fragment shaders, links the program, deletes temporary shader objects, and
  returns the program handle (`>= 1`). On compile/link error writes up to `lcap`
  UTF-8 bytes of the info log to `lp` and returns `0`.
- **Context loss:** On context loss + restore, the host clears its handle table
  and calls exported `firn_web_gl_restored()`.

### 4.2 Complete `firn_gl_*` Import Table (43 functions)

| Import (`env.*`) | Wasm Signature | Notes |
|---|---|---|
| `firn_gl_init` | `(flags: i32) -> i32` | Create GLES3/WebGL2 context (`flags = 0` default). Returns `1` on success, `0` to fall back to software Canvas2D. |
| `firn_gl_size` | `(w: i32, h: i32) -> ()` | Resize backing drawing buffer to `w x h` device pixels. |
| `firn_gl_program` | `(vp: i32, vn: i32, fp: i32, fn: i32, lp: i32, lcap: i32) -> i32` | Compile+link shader program; `0` on error (log written to `[lp, lp+lcap)`). |
| `firn_gl_use_program` | `(p: i32) -> ()` | `glUseProgram(O[p])`. |
| `firn_gl_uniform_location` | `(p: i32, np: i32, nn: i32) -> i32` | Lookup uniform name `[np, np+nn)`; returns handle `>= 1` or `0`. |
| `firn_gl_uniform1i` | `(l: i32, v: i32) -> ()` | `glUniform1i`. No-op if `l == 0`. |
| `firn_gl_uniform1f` | `(l: i32, v: f64) -> ()` | `glUniform1f` (cast `f64` -> `f32`). |
| `firn_gl_uniform2f` | `(l: i32, a: f64, b: f64) -> ()` | `glUniform2f`. |
| `firn_gl_uniform4f` | `(l: i32, a: f64, b: f64, c: f64, d: f64) -> ()` | `glUniform4f`. |
| `firn_gl_create_buffer` | `() -> i32` | Create VBO handle. |
| `firn_gl_bind_buffer` | `(target: i32, b: i32) -> ()` | `glBindBuffer(target, O[b])`. |
| `firn_gl_buffer_data` | `(target: i32, p: i32, n: i32, usage: i32) -> ()` | Upload `[p, p+n)` bytes, or allocate `n` uninitialized bytes if `p == 0`. |
| `firn_gl_buffer_sub_data` | `(target: i32, off: i32, p: i32, n: i32) -> ()` | `glBufferSubData`. |
| `firn_gl_create_vertex_array` | `() -> i32` | Create VAO handle. |
| `firn_gl_bind_vertex_array` | `(v: i32) -> ()` | `glBindVertexArray(O[v])`. |
| `firn_gl_enable_vertex_attrib_array` | `(idx: i32) -> ()` | `glEnableVertexAttribArray`. |
| `firn_gl_vertex_attrib_pointer` | `(idx: i32, size: i32, ty: i32, norm: i32, stride: i32, off: i32) -> ()` | `glVertexAttribPointer` (`norm != 0` -> true). |
| `firn_gl_vertex_attrib_divisor` | `(idx: i32, div: i32) -> ()` | `glVertexAttribDivisor`. |
| `firn_gl_create_texture` | `() -> i32` | Create texture handle. |
| `firn_gl_bind_texture` | `(target: i32, tex: i32) -> ()` | `glBindTexture(target, O[tex])`. |
| `firn_gl_active_texture` | `(unit: i32) -> ()` | `glActiveTexture(unit)`. |
| `firn_gl_tex_image_2d` | `(target: i32, level: i32, ifmt: i32, w: i32, h: i32, fmt: i32, ty: i32, p: i32, n: i32) -> ()` | `glTexImage2D` (`p == 0` -> null pixels). |
| `firn_gl_tex_sub_image_2d` | `(target: i32, level: i32, x: i32, y: i32, w: i32, h: i32, fmt: i32, ty: i32, p: i32, n: i32, rl: i32) -> ()` | `glTexSubImage2D` with `GL_UNPACK_ROW_LENGTH = rl`. |
| `firn_gl_tex_parameteri` | `(target: i32, pname: i32, val: i32) -> ()` | `glTexParameteri`. |
| `firn_gl_create_framebuffer` | `() -> i32` | Create FBO handle. |
| `firn_gl_bind_framebuffer` | `(target: i32, fbo: i32) -> ()` | `glBindFramebuffer(target, fbo ? O[fbo] : 0)`. |
| `firn_gl_framebuffer_texture_2d` | `(target: i32, attach: i32, textarget: i32, tex: i32, level: i32) -> ()` | `glFramebufferTexture2D`. |
| `firn_gl_check_framebuffer_status` | `(target: i32) -> i32` | `glCheckFramebufferStatus`. |
| `firn_gl_blit_framebuffer` | `(sx0: i32, sy0: i32, sx1: i32, sy1: i32, dx0: i32, dy0: i32, dx1: i32, dy1: i32, mask: i32, filter: i32) -> ()` | `glBlitFramebuffer` (triggers present when bound to FBO 0). |
| `firn_gl_copy_tex_sub_image_2d` | `(target: i32, level: i32, xoff: i32, yoff: i32, x: i32, y: i32, w: i32, h: i32) -> ()` | `glCopyTexSubImage2D`. |
| `firn_gl_viewport` | `(x: i32, y: i32, w: i32, h: i32) -> ()` | `glViewport`. |
| `firn_gl_scissor` | `(x: i32, y: i32, w: i32, h: i32) -> ()` | `glScissor`. |
| `firn_gl_enable` | `(cap: i32) -> ()` | `glEnable`. |
| `firn_gl_disable` | `(cap: i32) -> ()` | `glDisable`. |
| `firn_gl_blend_func_separate` | `(src_rgb: i32, dst_rgb: i32, src_a: i32, dst_a: i32) -> ()` | `glBlendFuncSeparate`. |
| `firn_gl_clear_color` | `(r: f64, g: f64, b: f64, a: f64) -> ()` | `glClearColor`. |
| `firn_gl_clear` | `(mask: i32) -> ()` | `glClear`. |
| `firn_gl_draw_arrays` | `(mode: i32, first: i32, count: i32) -> ()` | `glDrawArrays`. |
| `firn_gl_draw_arrays_instanced` | `(mode: i32, first: i32, count: i32, instances: i32) -> ()` | `glDrawArraysInstanced`. |
| `firn_gl_read_pixels` | `(x: i32, y: i32, w: i32, h: i32, p: i32) -> ()` | `glReadPixels(..., GL_RGBA, GL_UNSIGNED_BYTE, p)` (`w * h * 4` bytes). |
| `firn_gl_delete` | `(kind: i32, id: i32) -> ()` | Delete object (`kind` `1..6`) and clear table slot `id`. |
| `firn_gl_get_error` | `() -> i32` | `glGetError`. |
| `firn_gl_finish` | `() -> ()` | `glFinish`. |

---

## 5. Capabilities (`module "env"`, Optional Per-App Imports)

All capability imports are optional at the host level: a module only imports
what its Firn imports reach. Hosts may deny a capability cleanly via the return
codes below.

### 5.1 Storage & Timezone (`lib/plat/web.fi`)
| Import | Wasm Signature | Semantics |
|---|---|---|
| `firn_web_store_get` | `(kp: i32, kn: i32, p: i32, cap: i32) -> i32` | Read key-value entry into `[p, p+cap)`. Returns bytes written (`0` if absent). |
| `firn_web_store_set` | `(kp: i32, kn: i32, p: i32, n: i32) -> ()` | Persist UTF-8 value for key. |
| `firn_web_location` | `(p: i32, cap: i32) -> i32` | Write current app route/query path into `[p, p+cap)`. Returns bytes written. |
| `firn_web_lang` | `(p: i32, cap: i32) -> i32` | Write the user's language tag (`de-DE`) into `[p, p+cap)`; 0 = unknown. Returns bytes written. |
| `firn_web_tz` | `(lo: i32, hi: i32) -> i32` | Local timezone offset in minutes **east** of UTC at Unix timestamp `((hi << 32) | lo)` seconds. |

### 5.2 Clipboard (`lib/plat/webclip.fi`)
| Import / Export | Wasm Signature | Semantics |
|---|---|---|
| Import `firn_web_clip_write` | `(mp: i32, mn: i32, p: i32, n: i32) -> i32` | Write data `[p, p+n)` with MIME type `[mp, mp+mn)`. Returns `1` accepted, `0` unsupported. |
| Import `firn_web_clip_read` | `(mp: i32, mn: i32) -> ()` | Request async clipboard read for MIME type; host responds via `firn_web_clip`. |
| Export `firn_web_clip` | `(mp: i32, mn: i32, dp: i32, dn: i32, ok: i32) -> i32` | Async clipboard read reply (`ok`: `1`/`0`). |

### 5.3 Files, Dialogs, Downloads & Notifications (`lib/plat/webdialog.fi`, `webdir.fi`, `webdownload.fi`)
| Import / Export | Wasm Signature | Semantics |
|---|---|---|
| Import `firn_web_dialog_message` | `(kind: i32, tp: i32, tn: i32, xp: i32, xn: i32, buttons: i32) -> i32` | Sync alert/confirm (`buttons`: `0` OK, `1` OK/Cancel, `2` Yes/No; returns `0` none, `1` OK, `2` Cancel, `3` Yes, `4` No). |
| Import `firn_web_dialog_color` | `(tp: i32, tn: i32, rgb: i32) -> i32` | Async color picker (`rgb` = `0xRRGGBB`); replies via `firn_web_dialog("color", hex, ok, 0)`. |
| Import `firn_web_dialog_file` | `(ap: i32, an: i32, multi: i32) -> i32` | Async file picker (`accept` filter, `multi != 0`); streams each file via `firn_web_dialog(name, bytes, 1, idx)` then `(0,0,0,0, 2|0, 0)`. |
| Import `firn_web_dialog_dir` | `() -> i32` | Async directory picker; streams entries via `firn_web_dialog(path, rec16, 3, is_dir)` (rec16 = `u64 size`, `i64 mtime_ms`), ends with `status=4` (count) or `5` (cancel). |
| Import `firn_web_download` | `(np: i32, nn: i32, mp: i32, mn: i32, p: i32, n: i32) -> i32` | Save file `(name, mime, bytes)`; returns `1` on success, `0` on failure. |
| Import `firn_web_notify` | `(tp: i32, tn: i32, bp: i32, bn: i32, ip: i32, inn: i32, tagp: i32, tagn: i32) -> i32` | Post desktop/browser notification; returns handle `>= 1` or `0`. Click/close fire `firn_web_dialog("notify-click"|"notify-close", "", 1, id)`. |
| Import `firn_web_notify_close` | `(id: i32) -> i32` | Dismiss notification `id`; returns `1` if active, `0` otherwise. |
| Export `firn_web_dialog` | `(mp: i32, mn: i32, dp: i32, dn: i32, status: i32, id: i32) -> i32` | Unified async reply callback for dialogs, pickers, and notifications. |

### 5.4 Network & Streams (`lib/plat/web.fi`)
| Import / Export | Wasm Signature | Semantics |
|---|---|---|
| Import `firn_web_fetch` | `(id: i32, mp: i32, mn: i32, up: i32, un: i32, bp: i32, bn: i32) -> ()` | Async HTTP request `(id, method, url, body)`. Replies via `firn_web_fetch_done`. |
| Import `firn_web_stream_open` | `(up: i32, un: i32) -> ()` | Open SSE/host event stream at URL. |
| Import `firn_web_stream_close` | `() -> ()` | Close active event stream. |
| Import `firn_web_navigate` | `(up: i32, un: i32) -> ()` | Navigate/open URL. |
| Export `firn_web_fetch_done` | `(id: i32, status: i32, p: i32, n: i32) -> i32` | HTTP response (`status = 0` on network error). |
| Export `firn_web_stream_event` | `(ep: i32, en: i32, dp: i32, dn: i32) -> i32` | Stream or lifecycle event (`"vis"`, `"focus"`, `"motion"`, `"ready"`, `"msg"`, `"ping"`). |
| Export `firn_web_stream_state` | `(open: i32) -> i32` | Stream connection state (`1` open, `0` closed/error). |

### 5.5 Audio (`lib/plat/webaudio.fi`, `demos/webdemo/webaudio.js`)
| Import (`env.*`) | Wasm Signature | Semantics |
|---|---|---|
| `firn_web_audio_open` | `(rate: i32, channels: i32) -> i32` | Open PCM f32 stream; returns handle `>= 1` or `0`. |
| `firn_web_audio_room` | `(id: i32) -> i32` | Free ring-buffer frames available for writing. |
| `firn_web_audio_push` | `(id: i32, p: i32, frames: i32) -> i32` | Push interleaved `f32` frames from `p`; returns frames accepted. |
| `firn_web_audio_queued` | `(id: i32) -> i32` | Queued frames awaiting playback. |
| `firn_web_audio_pause` | `(id: i32, on: i32) -> i32` | Pause (`1`) or resume (`0`). |
| `firn_web_audio_flush` | `(id: i32) -> i32` | Drop queued audio frames. |
| `firn_web_audio_close` | `(id: i32) -> ()` | Close stream `id`. |
| `firn_web_audio_state` | `(id: i32) -> i32` | AudioContext state (`0` closed, `1` suspended, `2` running). |
| `firn_web_audio_mode` | `(id: i32) -> i32` | Backend mode (`0` none, `1` AudioWorklet, `2` ScriptProcessor). |
| `firn_web_audio_played` | `(id: i32) -> i32` | Cumulative frames played. |
| `firn_web_audio_latency` | `(id: i32) -> i32` | Estimated output latency in frames. |

### 5.6 Platform Text & Lazy Font Packs (`lib/plat/webfont.fi`, `lib/plat/webfaces.fi`)
| Import / Export | Wasm Signature | Semantics |
|---|---|---|
| Import `firn_web_text_probe` | `() -> i32` | Returns `1` if host platform glyph rasterizer is available, else `0`. |
| Import `firn_web_text_advance` | `(cp: i32, size: f64, weight: i32) -> f64` | Advance width of Unicode code point `cp` in px. |
| Import `firn_web_text_pair` | `(a: i32, b: i32, size: f64, weight: i32) -> f64` | Kerning adjustment for pair `(a, b)` in px. |
| Import `firn_web_text_vmetrics` | `(size: f64, weight: i32, out: i32) -> i32` | Writes `[ascent: f64, descent: f64]` to `out`; returns `1` on success. |
| Import `firn_web_text_glyph` | `(cp: i32, size: f64, weight: i32, slant: i32, qx: i32, buf: i32, cap: i32, meta: i32) -> i32` | Rasterize alpha8 bitmap into `buf` (cap bytes) and `[w, h, left, top]` (`4x i32`) into `meta`. Returns bytes written or `-1` on overflow. |
| Import `firn_web_face_size` | `(idx: i32) -> i32` | Byte length of lazy font pack face `idx` (`0` if unavailable). |
| Import `firn_web_face_read` | `(idx: i32, p: i32, n: i32) -> i32` | Copy face `idx` into `[p, p+n)`; returns bytes written. |
| Export `firn_web_font_backend` | `(mode: i32) -> ()` | Optional; `0` embedded TTF, `1` platform rasterizer. |
| Export `firn_web_font_stat` | `(idx: i32) -> f64` | Optional; diagnostic counter lookup. |

---

## 6. Host Conformance Matrix

| Capability Group | Browser (`demos/webdemo/firn.js`) | OrientOS (`wasm-host`) | Node CLI (`tools/wasm/run.mjs`) |
|---|---|---|---|
| Core `firn.*` (`write`, `read`, `exit`, `clock_ns`, `random`, `sleep_ns`) | Full | Full | Full |
| Shared memory + `0xFE` atomics + `firn.thread_spawn` | Web Workers + SAB (needs COOP/COEP) | OS threads + shared linear memory | `worker_threads` + SAB |
| Software Canvas (`firn_web_present[_rect]`, input events) | Full | Full (window surface) | N/A |
| GPU Bridge (`firn_gl_*`, 43 calls) | WebGL2 | Native GLES3 / OpenGL | N/A |
| Capabilities (Store, Clipboard, Dialogs, Download, Net, Audio) | Browser APIs | OrientOS capability services | Stubs (`services_host.mjs`) |
