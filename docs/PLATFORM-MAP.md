# Firn platform map (read this FIRST)

RULE: Search here, then in `docs/LIBS.md` (generate it first: `bash tools/gen_libs_index.sh`, not in git) or `grep -r` in `lib/`, then the `search` tool (typ lib). Build a new lib ONLY if nothing fits. No duplicates: extend the existing module.

Format: `area | entry file | purpose | call`. Import path = file path without `lib/` and `.fi` (`std/fs.fi` -> `import std.fs`). Exact signatures: header comment of the entry file or `docs/LIBS.md`.

## std (lib/std, 100 modules, topic docs: SKRIPT-LIBS.md, APPLICATION_LIBS.md)
- `std/io.fi` | file read/write, text | `io.read_file_text(path)`
- `std/fs.fi`, `std/fsx.fi`, `std/dir.fi`, `std/glob.fi`, `std/safefs.fi` | files, dirs, atomic writes, globbing
- `std/str.fi`, `std/text.fi`, `std/textfmt.fi`, `std/pystr.fi` | strings, formatting
- `std/vec.fi`, `std/map.fi`, `std/deque.fi`, `std/heap.fi`, `std/dict.fi`, `std/pycoll.fi`, `std/itertools.fi` | collections (methods: `v.push(1)`, `m.set(k, v)`, `s.add(k)`; `Vec`/`Map`/`Set` need no import)
- `std/simd.fi`, `std/cpu.fi`, `std/lanes/{vf4,vi4,vu16,vf8,vi8,vmask,vconv}.fi` | SIMD: raw `v128` wrappers, CPU features, typed lanes f32x4/i32x4/u8x16/f32x8/i32x8 (docs/SIMD.md) | `vf4.load(p).add(vf4.splat(1.0)).hsum()`
- `std/json.fi`, `std/csv.fi`, `std/xml.fi`, `std/nbt.fi`, `std/base64.fi` | parse/emit formats
- `std/time.fi`, `std/log.fi`, `std/args.fi`, `std/cmdline.fi`, `std/env.fi`, `std/process.fi`, `std/shell.fi` | clocks, logging, CLI, spawn
- `std/hash.fi`, `std/md5.fi`, `std/tar.fi`, `std/extract.fi`, `std/stats.fi`, `std/mathx.fi`, `std/rng.fi` | hashes, archives, math
- `std/math.fi` | math, also the ONE place for bits of a u64: leading zeros (64 for 0), bit length, floor/ceil log2, upper half of a 64x64 product (intrinsics `__clz64`, `__mulhi64`; never hand-roll them) | `math.leading_zeros(v)`, `math.bit_length(v)`, `math.ilog2(v)`, `math.ceil_log2(v)`, `math.mul_hi(a, b)`
- `std/pool.fi`, `std/scope.fi`, `std/rc.fi`, `std/mem.fi` | worker pool, scopes, refcount, memory
- `mem/slab.fi` | fixed-size object allocator, no GC (`--no-gc`, docs/NOGC.md) | `slab.slab_new(size)`, `slab.slab_alloc(&s)`, `slab.slab_free(&s, p)`, `slab.slab_destroy(&s)`
- `std/dialog.fi`, `std/clipboard.fi`, `std/toast.fi` | native dialogs, clipboard, notifications (use via `services` in apps)
- `std/chars.fi` | methods of the `char` type (`c.is_alpha()`, `is_digit`, `to_upper`, `to_digit(radix)`, `len_utf8`), `char.from_u32(n)`, `chars.collect(s)` | loaded without import when `.name(` or `chars.` is used
- `std/textiter.fi` | the decoder behind `for c in s` and the byte view `s.bytes()` (`count`, `get`, `to_vec`) | loaded by the prelude for every `for .. in` that is not a range
- `std/chartables.fi` | GENERATED Unicode 14 tables for `std.chars` (`tools/unicode_char/gen.py`) | `import std.chartables`
- `std/tostr.fi` | `x.to_str()` on i8..i64, u8..u64, isize, usize, f32, f64, bool (shortest round-trip floats, same text as f-strings) | `import std.tostr`, `let s: str = n.to_str()`
- `std/strmethods.fi` | C# style string methods on `str` and views: `to_upper`, `to_lower`, `replace`, `split`, `join`, `substring`, `index_of`, `repeat`, `pad_left`, `pad_right`, `char_count` (with `std.str`: `trim`, `contains`, `starts_with`, `ends_with`, `is_empty`, `length`) | loaded without import when `.name(` is used (docs/PRELUDE.md), `s.to_upper()`
- `std/vecmethods.fi` | closure methods on `Vec[T]`: `map`, `filter`, `each`/`for_each`, `any`, `all`, `count`, `find` (-> `Option[T]`), `sum`, `sort_by`; callbacks take the element by value | loaded without import when a call passes a lambda (`v.map(|x| x * k)`, `.sum()`), C# aliases `Select`/`Where`/`ForEach`/`Any`/`All`/`Sum`, struct elements opt in with `impl Elem for Row {..}` (docs/CLOSURES.md)
- `std/nummethods.fi` | `abs`, `min`, `max`, `clamp`, `pow` on i32, i64, usize, f64; `sqrt`, `sin`, `cos`, `tan`, `floor`, `ceil`, `round`, `trunc`, `to_int` on f64 | loaded without import, `x.sqrt()`
- `std/fs.fi` | also `fs.read_text(path)`, `fs.read_bytes(path)`, `fs.write_text(path, s)`, `fs.append_text(path, s)` (File.ReadAllText and friends, `FsError!` unions) | `fs.read_text(p) catch ""`
- `std/parse.fi` | C#-style parsing into error unions `ParseError!T` (Empty, Invalid, Overflow) and `try_*` with an out pointer | `int.parse(readln())` (exit 101 on bad text), `int.parse(s) catch 0`, `f64.parse_checked(s)`, `int.try_parse(s, &n)`, `parse.to_i32(s) catch 0`, `parse.try_f64(s, &x)`
- `std/format.fi` | numbered placeholders `{0}` `{1}` (`{{` `}}` literal braces) for `str` arguments, 0 to 5 arguments | `import std.format`, `format.format2("{0}-{1}", a.to_str(), b.to_str())`
- `std/testkit.fi` | assertions for `#[test]`
- `std/derive.fi` | runtime of `#[derive(Debug, Eq, Ord, Hash, Clone, Default)]` (docs/DERIVE.md): interfaces Debug/Hash/Clone for scalars, str helpers | `#[derive(Debug, Eq)] struct P { x: i32 }`, `p.debug()`
- `std/derive_read.fi` | reading side of `#[derive(Json)]`: what a generated `T.from_json(text)` calls (errors `JsonReadError`), on `std/json.fi` | `Point.from_json(s) catch fallback`
- `std/testfake.fi` | substitutes for clock, random bytes, files in `--test` builds (switched on through `std.mock`, docs/TEST-SUBSTITUTES.md; `std/testbuild.fi` = is this a test build) | `mock.clock_set(0)`, `mock.random_seed(1)`, `mock.files_begin()`
- `std/mock.fi` | spies with scripted returns, argument asserts, ordered call log | `mock.spy_call2(mock.spy_from_ctx(ctx), a, b)`, `mock.assert_calls(&spy, 2)`, `mock.assert_log(&log, "a,b")`

## Crypto (lib/std/crypto)
- `sha256.fi sha512.fi sha1.fi blake2b.fi hmac.fi hkdf.fi argon2.fi aes.fi gcm.fi chacha.fi x25519.fi ed25519.fi p256.fi ecdsa.fi rsa.fi random.fi keyring.fi` | primitives | `sha256.sha256(ptr, len, out_ptr)`; secrets: `std/secret.fi`

## Net (lib/net, lib/tls, lib/ws, lib/http, lib/async)
- `net/http.fi` | blocking HTTP(S) client, redirects, gzip/br/zstd bodies
- `http/server.fi` (facade; parts `http/hs_*.fi`: types, app, conn, reply, ws, http, loop, read, h2*) | HTTP/1.1 + HTTP/2 (ALPN h2, h2c) server + WebSocket + SSE + TLS 1.3 | `http.app(port)`, `http.reply(r, 200, "text/plain", "hi")`
- `net/transport.fi` | shared socket/TLS transport for h2/pg/mysql/ws (tp_connect, tp_start_tls, tp_write, tp_fill, tp_need) | `tr.tp_connect(&c.tp, addr, port)`, `tr.tp_write(&c.tp, p, n)`
- `net/h2.fi`, `net/h2conn.fi`, `net/hpack.fi`, `net/h2frame.fi` | HTTP/2 client (multiplexing, flow control, ALPN h2; docs/HTTP2.md) | `h2.h2_request(&c, "GET", "https", host, "/", "", 0, 0)`
- `webfw/wf_web.fi` + `wf_*.fi` | web framework on http/server: router, middleware, JSON/query/form/cookies, sessions, static (ETag/Range), gzip/zstd, CORS, rate limit, auth, templates | docs/WEBFRAMEWORK.md, `examples/webfw/app.fi`, `wf_web.get(&w, "/u/:id", h)`
- `ws/ws.fi` | WebSocket codec + client (ws://, wss://)
- `tls/tls.fi` (client 1.3/1.2), `tls/tls_server.fi`, `tls/x509.fi`, `tls/trust.fi` | TLS, certs, system roots
- `net/dns.fi`, `net/dnsd.fi`, `net/addrinfo.fi`, `net/tcp.fi`, `net/udp.fi`, `net/idn.fi`, `net/ip6.fi` | DNS, sockets
- `async/loop.fi` | event loop (fds, timers) | `async/ahttp.fi` async HTTP, `async/adns.fi`, `async/wsc.fi` | `async/fut.fi` `Fut[T]` + `block_on` + `sleep_ms` for `async fn`/`.await` (docs/ASYNC.md)
- `mdns/`, `ssdp/`, `webdav/`, `bluetooth/`, `cast/` | discovery, WebDAV, BT, casting

## Data (lib/db, lib/parquet)
- `db/sqlite.fi` | embedded SQL DB, real SQLite 3 file format (SQL subset, docs/DB.md) | `sqlite.db_open("x.db", sqlite.OPEN_CREATE)`, `db_exec`, `db_prepare`, `stmt_step`
- `pg/pg.fi` | PostgreSQL client (SCRAM-SHA-256/md5, TLS, simple+extended+prepared; docs/PG.md) | `pg.pg_connect(&c, addr, 5432, user, pw, db, pg.TLS_OFF, host, 0, 0, 0)`, `pg.pg_query(&c, sql, &r)`
- `mysql/mysql.fi` | MySQL/MariaDB client (native + caching_sha2 auth, TLS 1.2/1.3, text + prepared; docs/MYSQL.md) | `mysql.my_connect(&c, addr, 3306, user, pw, db, mysql.TLS_OFF, host, 0, 0, 0)`, `mysql.my_query(&c, sql, &r)`
- `parquet/` | Parquet reader

## Compression (lib/compress, lib/zip) — docs/COMPRESSION.md
- `compress/auto.fi` | detect + decode any format, whole or streaming | `auto.decompress_limited(p, n, max, &out)`
- `compress/flate/` (the one DEFLATE inflater, used by `std/deflate.fi` and `compress/gzip.fi`), `compress/crc32_slice.fi` (the one CRC-32; folds with `crc32_clmul.fi` on PCLMUL), `compress/adler32.fi` (the one Adler-32)
- `compress/gzip.fi zstd.fi zstd_enc.fi lzma.fi lzma_enc.fi bz2.fi brotli.fi lz4.fi snappy.fi`, `zip/zip.fi`, `std/deflate.fi`

## Media
- `image/picture.fi` | Pillow-like facade (PNG/JPEG/WebP/GIF) | `picture.open("in.jpg")`; codecs `jpeg/`, `webp/`, `gif/`, `jxl/`, `svg/`
- `qr/qr.fi`, `qr/qrdec.fi`, `barcode/` | QR/barcode encode+decode
- `photo/` | camera pipeline: `pipeline.fi`, `merge.fi`, `night.fi`, `portrait.fi`, `focus.fi`, `sr.fi`, `camjob.fi`, `campreset.fi`
- `audio/player.fi` | playback | `player.play_mp3("App", ptr, len, 80)`; `audio/mixer.fi`, `audio/synth.fi`, `audio/hub.fi`, `ton/`
- `media/audio/` (wav flac mp3 ogg_vorbis opus aac), `media/video/vidsource.fi` (h264 vp8 vp9 av1), `media/mp4.fi`, `media/webm.fi`, `media/demux.fi`, `av1/` | decoders (docs/FORMATS.md, VIEWERS.md)
- `scene3d/` (docs/SCENE3D.md), `gpu/` (GL/Vulkan), `paint/`, `font/` | 3D, GPU, 2D paint, fonts
- `gpu/compute/` (docs/GPU-COMPUTE.md) | compute on any GPU through Vulkan: `vk_compute.fi` runs kernels, `spvgen.fi` writes them as SPIR-V

## Documents
- `pdf/pdf.fi` | PDF writer | `pdf.pdf_new(&out, pdf.pdf_options_default())`, `pdf_page_begin`
- `docview/` | viewers PDF/DOCX/ODT/XLSX/PPTX (docs/VIEWERS.md); `print/`, `markdown/`, `html/`, `css/`, `dom/`, `highlight/`

## UI (lib/fui, 280 modules; docs/fui-quickstart.md, fui-kit.md, fui-gap-analysis.md)
- `fui/app.fi` | window + app loop | `app.window("Title", 400, 250)`, `app.quit(a)`
- `fui/fss/*.fi` | CSS-subset style sheet (`.fss`) reader, live reload, app glue (docs/fui-style.md) | `fss_load.load`, `fss_app.attach`, `fss_app.cls`; `fui/widgetcursor.fi` (cursor zone + hover/press layer of the standard widgets), `fui/appcheck.fi` + `appsweep.fi` (`--resize-check`)
- `fui/widget.fi`, `fui/listrow.fi`, `fui/editor.fi`, `fui/anim.fi`, `fui/a11y.fi`, `fui/bidi.fi`; `window/` (windows, shell thread), `input/`, `layout/`, `term/`

## App platform
- `appkit/` | config, log, crash, single_instance, update, catalog, texts, appinfo (docs/APPKIT.md) | `appkit/update.fi` signed self-update
- `services/` | ONE API for file open/save, dir pick, clipboard, dialog, store (docs/services-contract.md) | `services/svcfile.fi`, `svcdir.fi`, `svcclip.fi`, `svcdialog.fi`, `svcstore.fi`
- `compiler/src/darwin/`, `docs/MACOS.md`, `tools/macos/run.sh` | macOS Mach-O target (aarch64-macos, x86_64-macos), structural only
- `plat/`, `@linux @windows @android @web`, `android/`, `desktop/` | platform layers; `NAME.<os>.fi` twins pick the OS
- `i18n/i18n.fi` | catalogs, plurals, date/number formats; `i18n/human.fi`; apps use `appkit/texts.fi` (`tr`, `trn`)
- `mail/mail.fi` | SMTP/IMAP | `mail.message(from, to, subj, body)`, `mail.send(host, port, &m)`, `mail.send_login`
- `auth/`, `fleitec_id/`, `fleitec_login/` | OAuth, Fleitec-ID login

## Concurrency
- `jobs/jobs.fi` | CPU thread pool | `jobs.parallel_for(j, begin, end, chunk, body, ctx)`; `jobs/pmap.fi` parallel map over files
- `std/thread.fi` (spawn, join, scope with closures), `std/sync.fi` (Mutex, RwLock, Atomic, Arc, Once, Channel): the way to use threads (docs/THREADS.md)
- `std/pool.fi` | IO worker pool; `chan/` raw word channels under `Channel[T]`; `async/` event loop

## Toolchain and quality
- Playground `tools/playground/` (docs/PLAYGROUND.md): browser editor + Run, sandboxed compile/run server on 127.0.0.1:8123 | `bash tools/playground/run.sh`, test `bash tools/playground/test.sh`
- `cbind/` + `tools/cbind/firn_bindgen.fi` | C header import (`firn-bindgen`): preprocessor, C declaration parser, SysV layout, Firn externs/structs/consts, C glue for inline/macros (docs/CBIND.md) | `firn-bindgen --lib z /usr/include/zlib.h`
- `lib/toolchain/` (the `firn` driver: installer and projects) with `lib/toolchain/pkg/` (git dependencies, package index, SemVer, lock/pins; docs/PACKAGES.md); `tools/firn/firn` is the source-tree front door; `tools/pin/` (PIN-POLICY.md)
- `lib/diagnostics/` (diagnostic codes `codes.tsv`, `firn explain` pages, `firn fix`, `firn mcp`; gate `tools/diagcodes/run.sh`, docs/errors)
- Test: `firnc --test`, `lib/test/runner.fi`, `tools/testrunner/`; gate `bash test.sh --stage N` (tools/teststages/README.md)
- Property tests with shrinking: `#[test]` with parameters and `--test-contracts` (docs/PROPERTY-TESTS.md); compiler `compiler/src/proptest/`, runtime `std/prop/`; gate `tools/proptest/run.sh`
- Small programs: `--opt-level=release-small`, `--debug-file` (docs/SMALL-PROGRAMS.md, gate `tools/smallprog/run.sh`)
- Coverage `tools/coverage/firncov` (docs/COVERAGE.md); lint `tools/lint/run.sh`; format `tools/fmt/premerge.sh`; LSP `firnc --lsp` (tools/lsp); debugger docs/DEBUGGER.md, VS Code debug adapter `tools/dap/dap_server.py` (`bash tools/dap/run.sh`)
- Language: generics state `docs/GENERICS.md`, async plan `docs/design/async-await.md`, `docs/FIR.md`, interfaces `docs/ROUND46.md`, tuples `docs/TUPLES.md`, aliases `docs/TYPE_ALIASES.md`, errors `docs/ERROR_UNIONS.md`, closures `docs/CLOSURES.md`

## Domain libs
- `mc/` (610 Minecraft modules; docs/MC-LIBS.md), `brigadier/`, `rvemu/`, `hf/`, `bpe/`, `cuda/`, `rc/`, `compile: firnc1/`

## Before you build
- `grep -ril "<keyword>" lib docs/LIBS.md | head`
- `search(query, typ:"lib", projekt:"firn")`
- Comparison table with gaps vs .NET: JARVIS archive "Firn-Plattform vs .NET/Rust/Go".
- `editors/vscode-firn/`, `tools/release/windows/` | VS Code extension (LSP client, F5 run, tasks, snippets) and the Windows release archive + installer | docs/IDE.md, `bash tools/lsp/run.sh`
- `tools/firn/templates/` | `firn new cli|lib|web-api|desktop-app|game NAME` | docs/PACKAGES.md, `bash tools/firn/test_templates.sh`
- `tools/doc/firn_doc.py` | `firn doc` API docs (Markdown/HTML/search) from code | docs/PACKAGES.md
- `docs/BOOK/` | tutorial and cookbook, examples run as tests | `bash tools/book/run.sh`

- `lib/fui/kitpill.fi`: pill tabs, choice buttons, status dots, section captions, tags, solid buttons and badges for launcher style pages (used by examples/fleilauncher_ui).
