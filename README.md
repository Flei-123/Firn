<div align="center">

# Firn

**Code that reads like a script, runs like C and tells you about the bug before you do.**

Firn is a systems programming language with its own compiler, its own standard library and its own
UI toolkit. No LLVM, no libc, no package jungle: one install, one small executable.

[Try it in the browser](https://playground.fleitec.com) ·
[Install](#install) ·
[The Firn Book](docs/BOOK/README.md) ·
[Language reference](SPEC.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/readme/ridgeline-dark.png">
  <img alt="Ridgeline, a trail guide app with a contour map, a list of walks and a height profile" src="docs/readme/ridgeline-light.png" width="860">
</picture>

<sub>A desktop app written in Firn, down to the last pixel: [examples/fui_apps/ridgeline](examples/fui_apps/ridgeline)</sub>

</div>

## What it looks like

```rust firn
error Order { UnknownItem(str), SoldOut }

struct Item { price: i32, left: i32 }

fn total(shop: &Map[str, Item], basket: str) -> Order!i32 {
    var sum = 0
    for name in basket.split_whitespace() {
        let Some(item) = shop.get_opt(name) else { return Order::UnknownItem(name) }
        if item.left == 0 { return Order::SoldOut }
        sum += item.price
    }
    return sum
}

fn main() {
    var shop: Map[str, Item] = {}
    shop["tea"] = Item { price: 4, left: 10 }
    shop["cake"] = Item { price: 6, left: 2 }
    shop["soup"] = Item { price: 5, left: 0 }

    for basket in ["tea cake", "tea pizza", "soup"] {
        let answer = match total(&shop, basket) {
            Ok(sum) => f"{sum} euro",
            Err(Order::UnknownItem(name)) => f"we have no {name}",
            Err(Order::SoldOut) => "sold out",
        }
        println(f"{basket}: {answer}")
    }
}
```

```output
tea cake: 10 euro
tea pizza: we have no pizza
soup: sold out
```

No semicolons, no null, no exceptions, no lifetimes to write. Leave out one of the `Err` lines and it does
not compile.

## Install

Linux (x86-64):

```sh
curl -fsSL https://playground.fleitec.com/firn/install.sh | sh
```

Windows (PowerShell):

```powershell
irm https://playground.fleitec.com/firn/install.ps1 | iex
```

Linux needs the system linker: `sudo apt-get install -y binutils` (the installer stops and tells you if it
is missing). Windows needs nothing else. Then open a new terminal and pick a start:

```sh
firn new hello                && cd hello   && firn run    # console program
firn new web-api api          && cd api     && firn run    # http://localhost:8080/hello/firn
firn new desktop-app counter  && cd counter && firn run    # a window (Linux: X11 or XWayland)
```

`firn test` runs the tests, `firn build . -o NAME` writes the executable, `firn run file.fi` runs a single
file, `firn update` fetches the newest build and `firn uninstall` removes everything.
Pinning versions: [docs/TOOLCHAIN.md](docs/TOOLCHAIN.md).

## Why Firn

### It finds the bug while you are still typing

Most memory mistakes are compile errors, and the message says what happened, where, and what to do. No garbage
collector is needed for this and there is nothing to annotate.

```rust firn-error
fn main() {
    var names = Vec[str].new()
    names.push("Ada")
    let first = names[0..1]
    names.push("Grace")
    println(f"{first[0]}")
}
```

```output
error[F0492]: the view 'first' is used after 'names' could grow
  --> main.fi:6:16
   |
 6 |     println(f"{first[0]}")
   |                ^^^^^ here
   = note: 'first' points into 'names' (taken at 4:17); line 5:5 can move the buffer to a new address
   = help: finish with 'first' first, take it again afterwards, or copy the data
```

A function can state what it expects. Where the compiler can prove a call wrong, the program does not build;
where it cannot decide, the check runs:

```rust firn-error
fn percent(part: i32, whole: i32) -> i32
    requires whole > 0
{
    return part * 100 / whole
}

fn main() {
    println(percent(3, 0))
}
```

```output
error[F0591]: this call breaks 'requires whole > 0' of 'percent' (declared at 2:14); known here: whole = 0
```

A function can also promise what it stays away from: files, network, clock, randomness. The compiler follows
every call it makes:

```rust firn-error
fn discount(price: i64) -> i64 needs nothing {
    let hour = time.millis() / 3600000 % 24
    return if hour == 9 { price / 2 } else { price }
}

fn main() {
    println(discount(100))
}
```

```output
error[F0606]: `discount` declares `needs nothing` but also touches `clock`
```

Overflow, out-of-range indexes and lossy conversions stop the program with the exact place in every build
level except `release-fast`. What is guaranteed, and what is not: [docs/SAFETY.md](docs/SAFETY.md).

### Tests that come up with the cases themselves

Give a test parameters, and Firn makes up the inputs and shrinks a failure to the smallest one. This
innocent average has been wrong in many a textbook:

```rust firn-test
import std.testkit

fn average(a: i32, b: i32) -> i32 { return (a + b) / 2 }

#[test]
fn average_is_between(a: i32, b: i32) {
    let low = if a < b { a } else { b }
    testkit.assert_true(average(a, b) >= low, "average is too small")
}
```

```output
property failed: a = 1, b = 2147483647
panic: integer overflow in 'i32 + i32'
```

Tests can also set the clock, fix the random numbers and work in an empty file system of their own:
[docs/TEST-SUBSTITUTES.md](docs/TEST-SUBSTITUTES.md).

### As fast as Rust, with the checks left on

On average Firn executes slightly fewer instructions than `rustc -O`, and that is Firn checking every
addition for overflow while Rust in this setting does not.

<img alt="Bar chart: instructions executed by 37 programs in Firn with all checks, relative to rustc -O" src="docs/readme/rust.svg" width="860">

Instructions are counted, not timed, because they do not depend on what else the machine is doing. Both sides
use the same vector width. Rebuild it yourself: [bench/rust_suite.py](bench/rust_suite.py). Where Firn is
slower stays in the chart; so do the losses in [docs/BENCHMARKS.md](docs/BENCHMARKS.md).

Builds are quick too: in a 35,000 line program, checking after a changed line took 0.05 s (Rust 0.45 s)
and the release build 0.54 s (Rust 1.5 s). On a program of a million lines Rust's development build is
still ahead. Method and all numbers: [docs/compare/LANGUAGES.md](docs/compare/LANGUAGES.md).

### Small, and nothing underneath

`hello` is a 4 KB executable with no libc and no runtime to install. The window below is about 3 MB with
fonts, layout and drawing inside. The compiler writes the machine code itself, and a second compiler,
[written in Firn](lib/firnc1), compiles itself.

### One source, every platform

```rust firn-build
import fui.app

fn close(a: *mut app.App) {
    app.quit(a)
}

fn main() -> i32 {
    let a: *mut app.App = app.window("Test Window", 400, 250)
    app.label(a, "Hello, this is a test window!", 16)
    app.button(a, "Close", close)
    return app.run(a)
}
```

These lines are a Linux program, a Windows `.exe`, an Android app and a web page, without an `#ifdef`. For
more than a button there are themes, animation, charts, tables, text fields with IME, accessibility data and
GPU drawing: [docs/fui-quickstart.md](docs/fui-quickstart.md).

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/readme/dashboard-dark.png">
  <img alt="A dashboard with key figures, a line chart, a donut chart and bars" src="docs/readme/dashboard-light.png" width="860">
</picture>

<sub>[examples/fui_apps/dash](examples/fui_apps/dash), one file</sub>

### The libraries are already there

HTTP client and server, WebSocket, TLS 1.3, an SQL database that reads and writes SQLite files, JSON, zip,
zstd, PDF, JPEG, PNG, WebP, audio, regular expressions, QR codes, threads, GPU compute: written in Firn,
in this repository, without a single external dependency.

<details>
<summary><b>All areas and modules</b></summary>

| area | modules |
|---|---|
| core | `std.io`, `std.str`, `std.text`, `std.mem`, `std.vec`, `std.map`, `std.rc`, `std.math`, `std.num`, `std.bytes`, `std.base64`, `std.json`, `std.hash`, `std.md5`, `std.cpu` |
| system | `std.fs` (create, rename, remove, stat, atomic write), `std.dir`, `std.time` (clocks, `sleep_ms`, calendar, ISO 8601, time zones), threads and mutexes (`thread_start`/`thread_wait` in `lib/gc`, real threads on Linux and Windows), `std.process` (spawn, pipes, wait, kill, process groups; [docs/ROUND-PROCESS.md](docs/ROUND-PROCESS.md)), `std.shell` (open URL/path, known folders, find java), `std.pool` (worker threads), `std.secret` (keyring: Credential Manager / encrypted file; [docs/STD_ARCHIVES.md](docs/STD_ARCHIVES.md)) |
| network | `std.net` (TCP), `net.http` (HTTP/1.1 client: chunked, gzip, redirects, cookies, cache), `http.server` (HTTP/1.1 server: routes, GET/POST, headers, body, keep-alive, WebSocket, Server-Sent Events, optional TLS, pairing token), `ws.ws` (WebSocket client, `ws://` and `wss://`), `net.dns` (resolver: A/AAAA, CNAME, UDP+TCP, cache; [docs/DNS.md](docs/DNS.md)), `net.download` (parallel downloads, resume, ETag, mirrors, SHA check; [docs/DOWNLOAD.md](docs/DOWNLOAD.md)), `async.*` (event loop, non-blocking TCP/TLS, async HTTP, WebSocket client with reconnect; [docs/ASYNC.md](docs/ASYNC.md)), `net.dbus` (D-Bus client/service) |
| security | `tls.tls` (TLS 1.2 and 1.3 client with X.509 validation, [docs/TLS12.md](docs/TLS12.md)), `tls.tls_server` (TLS 1.3 server, P-256 certificates), `std.crypto.*` (SHA-1/256/512, HMAC, HKDF, AES-GCM, ChaCha20-Poly1305, X25519, P-256 ECDSA sign/verify, RSA verify, system randomness), `auth.oauth` / `auth.msa` (OAuth2/OIDC device code + PKCE, Microsoft/Xbox/Minecraft login chain; [docs/OAUTH.md](docs/OAUTH.md)) |
| data and documents | `std.deflate` (DEFLATE, zlib, gzip), `zip.zip` (read/write, ZIP64), `std.tar` / `std.extract` / `std.hashfile` (tar, tar.gz/zst/xz/bz2, one-call archive extraction, streaming hashes; [docs/STD_ARCHIVES.md](docs/STD_ARCHIVES.md)), `compress.*` (zstd, xz/LZMA2, brotli, bzip2, lz4, auto-detect; [docs/COMPRESSION.md](docs/COMPRESSION.md)), `db.*` (embedded SQL database, SQLite 3 file format; [docs/DB.md](docs/DB.md)), `markdown.*` (CommonMark + GFM; [docs/MARKDOWN.md](docs/MARKDOWN.md)), `qr.*` (QR encoder and decoder), `pdf.pdf` (PDF writer with embedded TrueType), `regex.regex` (linear time), `i18n.i18n` (catalogs, plural rules, number/date formats), `print.print` (IPP printing) |
| images and fonts | `jpeg.jpeg` (baseline + progressive), `webp.*` and `gif.*` (incl. animation; [docs/IMAGE_DECODERS.md](docs/IMAGE_DECODERS.md)), `paint.png` (PNG in and out, palette/16-bit/Adam7), `svg.*` (SVG painter), `font.*` (TrueType reader and rasteriser) |
| input | `input.input`: mouse, buttons, wheel, keys, text, volume and media keys; `/dev/uinput` on Linux, `SendInput` on Windows, one interface |
| UI | `window.window` (X11, Win32, Android), `fui.*` (incl. `fui.kit`: toast, sidebar, tiles, modal, search; `markdownview`, `richtext`, animated images, touch; [docs/fui-kit.md](docs/fui-kit.md), [docs/UI_EXTRAS.md](docs/UI_EXTRAS.md)), `plat.*`, `fuishell.*` |
| desktop | `desktop.*` (tray, notifications, file drop, watcher, autostart), `audio.*` (PCM, PulseAudio/waveOut, MP3 player); [docs/DESKTOP.md](docs/DESKTOP.md) |
| app framework | `appkit.*` (signed auto-update against store.fleitec.com, config, log, crash report, single instance, FleiTec-ID login), `tools/newapp.sh` (new app from template), `tools/pack/all.sh` (installers and packages for Windows, Linux, macOS, Android, OrientOS); [docs/APPKIT.md](docs/APPKIT.md), [docs/PACKAGING.md](docs/PACKAGING.md) |
| web page | `web.dom`: the page's DOM from `wasm32-browser` code -- query, create, text, attributes, styles, classes, events, `eval`; through one fixed JS file (`lib/web/dom.js`), no generator |
| web engine | `html`, `css`, `dom`, `layout`, `js`, `paint` -- the parts of a browser engine (HTML tokenizer and tree builder, CSS cascade, layout, painting, a JavaScript interpreter) |

`bash tools/gen_libs_index.sh` writes `docs/LIBS.md`, the index of every module with its API. For writing an
application: [docs/APPLICATION_LIBS.md](docs/APPLICATION_LIBS.md).

</details>

### Made to be written with an AI, too

`firn guide` prints a compact language reference that matches the installed version, every example in it
checked by the compiler. Point your assistant at [llms.txt](llms.txt) and it writes Firn instead of guessing.

## Learn it

* [The Firn Book](docs/BOOK/README.md): tutorial and cookbook, including "Coming from C#".
* [Compact reference](lib/guide/language.md): the whole language on one page, with the usual mistakes.
* [SPEC.md](SPEC.md): every rule.
* [Editor support](docs/IDE.md): VS Code extension with live errors, completion and debugging; `firnc --lsp` for others.
* Examples: [a phone as touchpad for your PC](examples/phone_remote) in 36 lines,
  [a web page whose logic is Firn](examples/dom), [a window without a toolkit](examples/window/main.fi),
  [all of them](examples).

## Where it stands

Firn is young and honest about it:

* **Before 1.0.** The language and the libraries can still change; what is frozen already is in
  [docs/STABILITY.md](docs/STABILITY.md). `firn update` installs the newest tested build, there is no stable
  channel yet.
* **The borrow check is not a proof.** It covers code outside `unsafe` and has listed gaps
  ([docs/SAFETY.md](docs/SAFETY.md)). Libraries still contain `unsafe`.
* **Platforms.** Linux x86-64 is the main one. Windows, Linux ARM64, Android and WebAssembly work. macOS
  binaries can be built but have never run on a real Mac.
* **In the browser** a program lives in the page's sandbox, like in every language: it loads data with `fetch` and
  stores it in the browser instead of opening files and sockets. Threads are not there yet.

Plans: [ROADMAP.md](ROADMAP.md).

## Targets

| `--target=` | output | runs on |
|---|---|---|
| `x86_64-linux` (default) | static ELF, no libc | Linux x86-64 |
| `aarch64-linux` | static ELF, no libc | Linux ARM64 |
| `x86_64-windows` | PE/COFF `.exe`, own import table, no C runtime | Windows x64 |
| `x86_64-android`, `aarch64-android` | shared library for an APK (`tools/android/build.sh`) | Android (NativeActivity, no Java) |
| `wasm32-browser` | `.wasm` module plus a small JS host | browsers, Node |

Options that apply everywhere: `--opt-level=dev|dev-fast|release-safe|release-small|release-fast`
([docs/SMALL-PROGRAMS.md](docs/SMALL-PROGRAMS.md)),
`--pic`, `--cpu=avx`, `--test` (built-in test runner), `--lsp` (language
server). `firnc --help` lists all of them. `--win-subsystem=windows` builds a
Windows GUI program without a console window.

Assemblers and linkers the targets need: GNU binutils (`as`, `ld`) for
x86-64 Linux, `aarch64-linux-gnu` binutils for ARM64 and Android, and
`x86_64-w64-mingw32` binutils for Windows (used only as assembler and linker;
no MinGW library enters the image). Android packaging additionally needs the
Android SDK build tools.

## Build from source

```sh
cargo build --release --manifest-path compiler/Cargo.toml
export FIRNLIB="$PWD/lib"
FIRNC=./compiler/target/release/firnc

$FIRNC -o /tmp/tour examples/tour.fi && /tmp/tour
# hello, Firn -- dist2 25, dist 5, box 12, sum 10

$FIRNC --target=x86_64-windows -o tour.exe examples/tour.fi
$FIRNC --target=wasm32-browser -o tour.wasm examples/tour.fi && node tools/wasm/run.mjs tour.wasm
```

The compiler in `compiler/` is written in Rust without external crates. `bash tools/gate/quick.sh` runs the
checks every change has to pass, `bash test.sh` the full suite (it takes hours). Before adding a library,
look whether it exists: `bash tools/gen_libs_index.sh`, then `docs/LIBS.md`.

## Licence

The whole repository -- compiler, standard library, tools, tests, examples --
is licensed under the **Mozilla Public License 2.0** ([LICENSE](LICENSE),
[NOTICE](NOTICE)). Every source file carries an `SPDX-License-Identifier`
line, which is authoritative for that file. There are no GPL files.

MPL-2.0 is file-based: programs you write in Firn are yours under any licence
and may be closed; changes to Firn's own files must stay open when you
distribute them. MPL-2.0 is compatible with the GPL.

Exceptions, each with its own permissive licence: the icon path data in
`lib/fui/ds_icons_data*.fi` (Fluent System Icons, MIT), and the Unicode data,
fonts and test fonts listed in [THIRD_PARTY.md](THIRD_PARTY.md) with their
licence texts in `LICENSES/`. [LICENSING.md](LICENSING.md) records where
files came from.
