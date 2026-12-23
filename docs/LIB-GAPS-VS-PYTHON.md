# LIB-GAPS-VS-PYTHON -- which Python stdlib features Firn still lacks

Status 2026-12-23. Every row was checked against the tree (module paths are real). The language
side is `docs/FIRN-VS-PYTHON.md`. Behaviour of the modules marked "= CPython" is pinned by tests
generated from CPython itself (`tools/libs_py_cross/`).

## 1. Inventory

| Python | Firn | Still missing |
|---|---|---|
| `heapq`, `deque`, `random` | `std.heap`, `std.deque`, `std.rng` (= CPython) | `random.choices/triangular/getstate` |
| `Counter`, `defaultdict`, `OrderedDict` | `std.dict` (methods: `inc get get_or set has remove keys len`), `std.pycoll` | `Counter` arithmetic; `ChainMap` |
| `dict` / `set` | `Map[K, V]`, `Set[K]` (`to_vec`), `Dict[V]`, `std.setops` | `for (k, v) in m` (compiler), generic keys (only scalars and `str`) |
| `list` | `Vec[T]`: `sort min max get pop first last contains index_of` for numbers and `str` | `index_of`/`contains` for structs (no derived `==`) |
| `bisect`, `itertools` | `std.bisect`, `std.itertools` (= CPython) | - |
| `functools` | `vec_reduce`, closures | `lru_cache` / memoize, `partial`, `cmp_to_key` |
| `math`, `statistics` | `std.math`, `std.mathx`, `std.stats`, `std.statx` | `NormalDist` |
| `decimal`, `fractions` | `num.bignum` (integers) | `Fraction`, `Decimal` |
| `numpy` | `std.stats` on `*f64`, plan in `docs/NDARRAY-PLAN.md` | typed ndarray |
| `datetime` | `std.time` (ISO 8601, tz database), `std.timefmt` (`strftime`/`strptime`, ISO week), `std.duration` (timedelta, month arithmetic) | - |
| `pathlib` | `std.path` (`PurePosixPath` parts = CPython, file operations) | `glob`/`iterdir` methods (`std.glob`, `std.fsx.walk`) |
| `str` methods | `std.pystr`, string methods | `partition`, `casefold`, `expandtabs`, `format_map` |
| `textwrap`, `shlex` | `std.textwrap`, `std.shlex` (= CPython) | - |
| `difflib` | `text.diff` (unified diff, patch), `text.fuzzy`, `std.difflib` (`ratio`, `get_close_matches` = CPython) | `SequenceMatcher` opcodes, `ndiff` |
| `re` | `lib/regex`, `std.pystr` | named-group helper |
| `tomllib`, `configparser` | `std.toml`, `std.ini` (= CPython) | TOML writer; YAML |
| `struct` | `std.binpack` (= CPython, without native `@` alignment) | - |
| `uuid` | `std.uuid` (v3, v4, v5, v7) | v1 |
| `unicodedata` | `std.unorm` (NFC, NFD, combining), `lib/str/ucd.fi` | NFKC/NFKD, `name()` |
| `hashlib`, `hmac`, `secrets` | `std.hash`, `std.md5`, `std.crypto.*` incl. `sha3`, `pbkdf2`, `scrypt` | `blake2s` |
| `json`, `csv`, `xml`, `base64` | `std.json`, `std.jsonstr`, `std.jsonl` (JSON Lines, streaming), `std.csv`, `std.xml`, `std.base64` | streaming inside one large document |
| `zlib gzip bz2 lzma zipfile tarfile` | `lib/compress`, `std.extract`, `std.tar`, `lib/zip` | - |
| `sqlite3`, `logging`, `argparse`, `unittest` | `lib/db`, `std.log`, `std.args`, `std.testkit` | - |
| `subprocess os sys tempfile glob shutil` | `std.process`, `std.env`, `std.args`, `std.fsx`, `std.glob`, `std.shell` | - |
| `socket urllib http.server asyncio threading` | `lib/net`, `net.web`, `lib/webfw` (+ multipart), `lib/async` (keep-alive, non-blocking DNS), `lib/jobs` | - |
| `smtplib imaplib` | `lib/mail` | - |
| `copy.deepcopy`, `pprint`, `timeit` | `vec_copy`, `time.monotonic_ns` | `deepcopy`, `pprint` (need reflection) |

## 2. Found by writing small programs

Written and run on 23.12.: config reader, log report with dates, CSV statistics, CLI with
subcommands, HTTP JSON client (`net.web` + `std.jsonstr`), file sync, text diff (`text.diff`),
unit conversion, SQLite inventory (`db.sqlite`), and probes for the C# names, number methods,
`Dict`/`Set`, `Option` returning accessors, sorting and generic structs. Larger programs with a
Python reference are in `examples/vs_python/`.

What still bends an ordinary program (language side, a library cannot fix it):

- `for x in f()` needs the value in a `let` first.
- `for (k, v) in map` does not exist.
- `_ = expr` is not a discard.
- A float precision needs its type letter: `{x:.3f}`, not `{x:.3}`.

## 3. Most useful next steps

1. `for (k, v) in m` and `for x in <call>` (compiler).
2. `Vec[T].new()` with a `T` of an imported module (only `vec_new[T]()` compiles there).
3. `lru_cache`, `Fraction`, `Decimal`.
4. YAML subset, typed ndarray.
