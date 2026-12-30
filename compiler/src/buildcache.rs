// SPDX-License-Identifier: MPL-2.0
use crate::cacheextras::{self, Extras};
use crate::disk::Seen;
use crate::keyhash::{digest_hex, KeyHasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

const MAGIC: &str = "FIRNCACHE1";
const OBJECT_MAGIC: &str = "FIRNOBJECT1";
// One build of a program of a million lines leaves about 430 MB behind (state, kept program,
// function cache); a smaller limit let one profile throw out the state of the other.
const DEFAULT_MAX_MB: u64 = 2048;
const STALE_TMP: Duration = Duration::from_secs(3600);
// Switches that change how the cache works, never what the compiler writes. `FIRNC` is not
// read by the compiler at all: scripts name the compiler to run with it.
const EXCLUDED_ENV: [&str; 7] = [
    "FIRNC", "FIRN_CACHE_DIR", "FIRN_CACHE_MAX_MB", "FIRN_NO_CACHE", "FIRN_CACHE_LOG", "FIRN_FNCACHE",
    "FIRN_FNCACHE_VERIFY",
];

static TAINT: AtomicBool = AtomicBool::new(false);
static INPUTS: Mutex<Vec<Input>> = Mutex::new(Vec::new());

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Input {
    File { path: String, sha: String },
    Env { name: String, value: Option<Vec<u8>> },
    EnvHas { name: String, set: bool },
}

pub(crate) fn record(input: Input) {
    if let Ok(mut v) = INPUTS.lock() {
        v.push(input);
    }
}

pub fn note_file(path: &Path, bytes: &[u8]) {
    record(Input::File {
        path: path.display().to_string(),
        sha: digest_hex(bytes),
    });
}

pub fn note_env(name: &str, value: &[u8], from_env: bool) {
    record(Input::Env {
        name: name.to_string(),
        value: if from_env { Some(value.to_vec()) } else { None },
    });
}

pub fn note_env_has(name: &str, set: bool) {
    record(Input::EnvHas { name: name.to_string(), set });
}

pub fn inputs() -> Vec<Input> {
    INPUTS.lock().map(|v| v.clone()).unwrap_or_default()
}

pub(crate) fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{:02x}", b)).collect()
}

pub(crate) fn unhex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 {
        return None;
    }
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()).collect()
}

pub(crate) fn input_line(i: &Input) -> String {
    match i {
        Input::File { path, sha } => format!("dep=file {} {}", hex(path.as_bytes()), sha),
        Input::Env { name, value: Some(v) } => format!("dep=env {} 1 {}", hex(name.as_bytes()), hex(v)),
        Input::Env { name, value: None } => format!("dep=env {} 0 -", hex(name.as_bytes())),
        Input::EnvHas { name, set } => format!("dep=has {} {} -", hex(name.as_bytes()), *set as u8),
    }
}

pub(crate) fn parse_input(v: &str) -> Option<Input> {
    let f: Vec<&str> = v.split(' ').collect();
    match f.as_slice() {
        ["file", path, sha] => Some(Input::File { path: String::from_utf8(unhex(path)?).ok()?, sha: sha.to_string() }),
        ["env", name, "1", val] => Some(Input::Env { name: String::from_utf8(unhex(name)?).ok()?, value: Some(unhex(val)?) }),
        ["env", name, "0", _] => Some(Input::Env { name: String::from_utf8(unhex(name)?).ok()?, value: None }),
        ["has", name, flag, _] => Some(Input::EnvHas { name: String::from_utf8(unhex(name)?).ok()?, set: *flag == "1" }),
        _ => None,
    }
}

pub(crate) fn input_holds(i: &Input) -> bool {
    match i {
        Input::File { path, sha } => match std::fs::read(path) {
            Ok(b) => digest_hex(&b) == *sha,
            Err(_) => false,
        },
        Input::Env { name, value } => {
            let now = std::env::var_os(name).map(|v| v.into_encoded_bytes());
            now == *value
        }
        Input::EnvHas { name, set } => std::env::var_os(name).is_some() == *set,
    }
}

pub fn taint() {
    TAINT.store(true, Ordering::SeqCst);
}

pub fn log(event: &str) {
    if std::env::var_os("FIRN_CACHE_LOG").is_some() {
        eprintln!("cache: {}", event);
    }
}

pub fn tainted() -> bool {
    TAINT.load(Ordering::SeqCst)
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct LinkInfo {
    pub kernel: bool,
    pub statics: bool,
    pub libs: Vec<String>,
    pub exports: Vec<String>,
}

impl LinkInfo {
    pub fn capture() -> LinkInfo {
        LinkInfo {
            kernel: crate::prof::is_kernel(),
            // The collector's state block is writable data like a `static mut`.
            statics: crate::statics::any()
                || crate::gc::emits_tables()
                || crate::pgo::instrument::enabled(),
            libs: crate::extfn::link_libs(),
            exports: crate::extfn::export_names(),
        }
    }
}

pub struct Entry {
    pub link: LinkInfo,
    pub asm: String,
}

pub struct Head {
    pub link: LinkInfo,
    /// Name of the entry for its objects: the key, joined with the extras.
    pub object_key: String,
    pub extras: Extras,
    path: PathBuf,
    offset: usize,
    len: usize,
    sum: String,
}

#[derive(Clone)]
pub struct Slot {
    pub dir: PathBuf,
    /// The text entry.
    pub key: String,
    /// The name its objects are stored under (`object_key`).
    pub objects: String,
}

pub fn cache_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("FIRN_CACHE_DIR") {
        if !d.is_empty() {
            return Some(PathBuf::from(d));
        }
    }
    let home = std::env::var_os("HOME")?;
    if home.is_empty() {
        return None;
    }
    Some(PathBuf::from(home).join(".cache").join("firn"))
}

pub fn disabled_by_env() -> bool {
    match std::env::var_os("FIRN_NO_CACHE") {
        Some(v) => !v.is_empty() && v != "0",
        None => false,
    }
}

fn max_bytes() -> u64 {
    let mb = std::env::var("FIRN_CACHE_MAX_MB")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(DEFAULT_MAX_MB);
    mb.saturating_mul(1024 * 1024)
}

fn push_field(h: &mut KeyHasher, tag: &str, data: &[u8]) {
    h.push(tag.as_bytes());
    h.push(b"\n");
    h.push(format!("{}", data.len()).as_bytes());
    h.push(b"\n");
    h.push(data);
    h.push(b"\n");
}

fn key_args(args: &[String]) -> Vec<&str> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "-o" {
            i += 2;
            continue;
        }
        if a == "--no-cache" || (a.starts_with("-o") && !a.starts_with("--")) {
            i += 1;
            continue;
        }
        out.push(a);
        i += 1;
    }
    out
}

fn base_hasher(args: &[String]) -> Option<KeyHasher> {
    let mut h = KeyHasher::new();
    push_field(&mut h, "compiler", crate::compiler_id::get()?.as_bytes());
    push_field(&mut h, "cwd", crate::package_world::cwd().as_bytes());
    for a in key_args(args) {
        push_field(&mut h, "arg", a.as_bytes());
    }
    push_field(&mut h, "ownership", crate::own::mode_name().as_bytes());
    let mut env: Vec<(String, Vec<u8>)> = std::env::vars_os()
        .filter_map(|(k, v)| {
            let k = k.into_string().ok()?;
            if k.starts_with("FIRN") && !EXCLUDED_ENV.contains(&k.as_str()) {
                Some((k, v.into_encoded_bytes()))
            } else {
                None
            }
        })
        .collect();
    env.sort();
    for (k, v) in &env {
        push_field(&mut h, "env", k.as_bytes());
        push_field(&mut h, "val", v);
    }
    Some(h)
}

fn push_manifests(h: &mut KeyHasher, manifests: &[String]) {
    for m in manifests {
        push_field(h, "manifest", m.as_bytes());
        let body = std::fs::read(m).unwrap_or_default();
        push_field(h, "manifest-body", &body);
    }
}

/// Names the function cache file of a build (`fncache/pack.rs`): everything but
/// the sources, so that an edited program finds its functions again.
pub fn function_key(args: &[String], manifests: &[String]) -> Option<String> {
    let mut h = base_hasher(args)?;
    push_field(&mut h, "functions", b"1");
    push_manifests(&mut h, manifests);
    Some(h.hex())
}

pub fn resolve_key(args: &[String], manifests: &[String]) -> Option<String> {
    let mut h = base_hasher(args)?;
    push_field(&mut h, "resolve", b"1");
    push_manifests(&mut h, manifests);
    Some(h.hex())
}

/// Names the result of one program: `resolve` is the `resolve_key`, `seen` what the module
/// search read and asked for. A full build and one that follows an edit get the same name, so
/// that an edit taken back finds the result from before.
pub(crate) fn program_key(resolve: &str, seen: &[Seen]) -> String {
    let mut h = KeyHasher::new();
    push_field(&mut h, "resolve", resolve.as_bytes());
    for s in seen {
        match s {
            Seen::File { path, sha } => {
                push_field(&mut h, "path", path.as_bytes());
                push_field(&mut h, "digest", sha.as_bytes());
            }
            Seen::Probe { path, exists } => {
                push_field(&mut h, "probe", path.as_bytes());
                push_field(&mut h, "exists", &[u8::from(*exists)]);
            }
        }
    }
    h.hex()
}

pub(crate) fn objects_dir(dir: &Path) -> PathBuf {
    dir.join("objects")
}

fn entry_path(dir: &Path, key: &str) -> PathBuf {
    objects_dir(dir).join(format!("{}.fc", key))
}

pub(crate) fn fast_sum(data: &[u8]) -> u64 {
    let mut h: u64 = 0x9E37_79B9_7F4A_7C15 ^ data.len() as u64;
    let mut chunks = data.chunks_exact(8);
    for c in chunks.by_ref() {
        let mut w = [0u8; 8];
        w.copy_from_slice(c);
        h = (h.rotate_left(5) ^ u64::from_le_bytes(w)).wrapping_mul(0x517C_C1B7_2722_0A95);
    }
    for b in chunks.remainder() {
        h = (h.rotate_left(5) ^ *b as u64).wrapping_mul(0x517C_C1B7_2722_0A95);
    }
    h ^ (h >> 32)
}

fn encode_head(link: &LinkInfo, extras: Option<&str>, asm: &str) -> String {
    let mut s = String::new();
    s.push_str(MAGIC);
    s.push('\n');
    s.push_str(&format!("kernel={}\n", link.kernel as u8));
    s.push_str(&format!("statics={}\n", link.statics as u8));
    for l in &link.libs {
        s.push_str(&format!("lib={}\n", l));
    }
    for x in &link.exports {
        s.push_str(&format!("export={}\n", x));
    }
    if let Some(digest) = extras {
        s.push_str(&format!("extras={}\n", digest));
    }
    s.push_str(&format!("len={}\n", asm.len()));
    s.push_str(&format!("sum={:016x}\n", fast_sum(asm.as_bytes())));
    s.push_str("---\n");
    s
}

struct ParsedHead {
    link: LinkInfo,
    extras: Option<String>,
    offset: usize,
    len: usize,
    sum: String,
}

fn parse_head(bytes: &[u8]) -> Option<ParsedHead> {
    let marker = b"\n---\n";
    let at = bytes.windows(marker.len()).take(4096).position(|w| w == marker)?;
    let head = std::str::from_utf8(&bytes[..at]).ok()?;
    let mut lines = head.lines();
    if lines.next()? != MAGIC {
        return None;
    }
    let mut link = LinkInfo::default();
    let mut len: Option<usize> = None;
    let mut sum: Option<String> = None;
    let mut extras: Option<String> = None;
    for l in lines {
        let (k, v) = l.split_once('=')?;
        match k {
            "extras" => extras = Some(v.to_string()),
            "kernel" => link.kernel = v == "1",
            "statics" => link.statics = v == "1",
            "lib" => link.libs.push(v.to_string()),
            "export" => link.exports.push(v.to_string()),
            "len" => len = v.parse().ok(),
            "sum" => sum = Some(v.to_string()),
            _ => return None,
        }
    }
    Some(ParsedHead { link, extras, offset: at + marker.len(), len: len?, sum: sum? })
}

fn decode(mut bytes: Vec<u8>) -> Option<Entry> {
    let ParsedHead { link, offset, len, sum, .. } = parse_head(&bytes)?;
    bytes.drain(..offset);
    if bytes.len() != len {
        return None;
    }
    if format!("{:016x}", fast_sum(&bytes)) != sum {
        return None;
    }
    let asm = String::from_utf8(bytes).ok()?;
    Some(Entry { link, asm })
}

pub(crate) fn touch(path: &Path) {
    if let Ok(f) = std::fs::File::options().append(true).open(path) {
        let _ = f.set_modified(SystemTime::now());
    }
}

pub fn lookup(dir: &Path, key: &str) -> Option<Entry> {
    let path = entry_path(dir, key);
    let bytes = std::fs::read(&path).ok()?;
    let e = decode(bytes)?;
    touch(&path);
    Some(e)
}

// An object belongs to the text it was assembled from, and the text depends on
// the files of `__include_str` as much as on the key.
fn object_key(key: &str, extras: Option<&str>) -> String {
    match extras {
        Some(digest) => digest_hex(format!("{}:{}", key, digest).as_bytes()),
        None => key.to_string(),
    }
}

pub fn lookup_head(dir: &Path, key: &str) -> Option<Head> {
    use std::io::Read;
    let path = entry_path(dir, key);
    let mut f = std::fs::File::open(&path).ok()?;
    let total = f.metadata().ok()?.len() as usize;
    let mut buf = vec![0u8; 4096.min(total)];
    f.read_exact(&mut buf).ok()?;
    let ParsedHead { link, extras: digest, offset, len, sum } = parse_head(&buf)?;
    if offset + len != total {
        return None;
    }
    let extras = match &digest {
        Some(d) => cacheextras::load(dir, d)?,
        None => Extras::default(),
    };
    if !extras.deps_hold() {
        return None;
    }
    touch(&path);
    let object_key = object_key(key, digest.as_deref());
    Some(Head { link, object_key, extras, path, offset, len, sum })
}

impl Head {
    pub fn read_asm(&self) -> Option<String> {
        let mut bytes = std::fs::read(&self.path).ok()?;
        if bytes.len() != self.offset + self.len {
            return None;
        }
        bytes.drain(..self.offset);
        if format!("{:016x}", fast_sum(&bytes)) != self.sum {
            return None;
        }
        String::from_utf8(bytes).ok()
    }
}

fn object_path(dir: &Path, key: &str, id: &str) -> PathBuf {
    objects_dir(dir).join(format!("{}.{}.o", key, id))
}

fn encode_object(obj: &[u8]) -> Vec<u8> {
    encode_blob(OBJECT_MAGIC, obj)
}

fn encode_blob(magic: &str, obj: &[u8]) -> Vec<u8> {
    let mut v = format!("{}\nlen={}\nsum={:016x}\n---\n", magic, obj.len(), fast_sum(obj)).into_bytes();
    v.extend_from_slice(obj);
    v
}

fn decode_object(bytes: Vec<u8>) -> Option<Vec<u8>> {
    decode_blob(bytes, OBJECT_MAGIC)
}

fn decode_blob(mut bytes: Vec<u8>, magic: &str) -> Option<Vec<u8>> {
    let marker = b"\n---\n";
    let at = bytes.windows(marker.len()).take(256).position(|w| w == marker)?;
    let head = std::str::from_utf8(&bytes[..at]).ok()?;
    let mut lines = head.lines();
    if lines.next()? != magic {
        return None;
    }
    let len: usize = lines.next()?.strip_prefix("len=")?.parse().ok()?;
    let sum = lines.next()?.strip_prefix("sum=")?.to_string();
    bytes.drain(..at + marker.len());
    if bytes.len() != len || format!("{:016x}", fast_sum(&bytes)) != sum {
        return None;
    }
    Some(bytes)
}

pub fn object_id(assembler: &str) -> String {
    let mut h = KeyHasher::new();
    push_field(&mut h, "assembler", assembler.as_bytes());
    h.hex()[..16].to_string()
}

pub fn lookup_object(slot: &Slot, id: &str) -> Option<Vec<u8>> {
    let path = object_path(&slot.dir, &slot.objects, id);
    let obj = decode_object(std::fs::read(&path).ok()?)?;
    touch(&path);
    Some(obj)
}

pub fn store_object(slot: &Slot, id: &str, obj: &[u8]) -> bool {
    if !entry_path(&slot.dir, &slot.key).is_file() {
        return false;
    }
    write_atomic(&slot.dir, &object_path(&slot.dir, &slot.objects, id), &encode_object(obj))
}

static TMP_SERIAL: AtomicU64 = AtomicU64::new(0);

pub(crate) fn write_atomic(dir: &Path, target: &Path, data: &[u8]) -> bool {
    use std::io::Write;
    let objs = objects_dir(dir);
    if std::fs::create_dir_all(&objs).is_err() {
        return false;
    }
    let nonce = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let serial = TMP_SERIAL.fetch_add(1, Ordering::Relaxed);
    let tmp = objs.join(format!(".tmp-{}-{}-{}", std::process::id(), nonce, serial));
    let written = std::fs::File::create(&tmp).and_then(|mut f| f.write_all(data).and_then(|_| f.flush()));
    if written.is_err() || std::fs::rename(&tmp, target).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return false;
    }
    prune(dir, max_bytes());
    true
}

const WASM_MAGIC: &str = "FIRNWASM3";

fn wasm_path(dir: &Path, key: &str) -> PathBuf {
    objects_dir(dir).join(format!("{}.wasm", key))
}

fn encode_wasm(extras: &Extras, binary: &[u8]) -> Vec<u8> {
    let mut v = format!("{}\n", WASM_MAGIC);
    v.push_str(&extras.lines());
    v.push_str(&format!("len={}\nsum={:016x}\n---\n", binary.len(), fast_sum(binary)));
    let mut out = v.into_bytes();
    out.extend_from_slice(binary);
    out
}

fn decode_wasm(mut bytes: Vec<u8>) -> Option<(Extras, Vec<u8>)> {
    let marker = b"\n---\n";
    let at = bytes.windows(marker.len()).take(1 << 20).position(|w| w == marker)?;
    let head = std::str::from_utf8(&bytes[..at]).ok()?;
    let mut lines = head.lines();
    if lines.next()? != WASM_MAGIC {
        return None;
    }
    let mut extras = Extras::default();
    let mut len: Option<usize> = None;
    let mut sum: Option<String> = None;
    for l in lines {
        let (k, v) = l.split_once('=')?;
        match k {
            "len" => len = v.parse().ok(),
            "sum" => sum = Some(v.to_string()),
            _ => extras.push_line(k, v)?,
        }
    }
    bytes.drain(..at + marker.len());
    if bytes.len() != len? || format!("{:016x}", fast_sum(&bytes)) != sum? {
        return None;
    }
    Some((extras, bytes))
}

pub fn lookup_wasm(dir: &Path, key: &str) -> Option<Vec<u8>> {
    let path = wasm_path(dir, key);
    let (extras, body) = decode_wasm(std::fs::read(&path).ok()?)?;
    if !extras.deps_hold() {
        return None;
    }
    touch(&path);
    extras.replay();
    Some(body)
}

pub fn store_wasm(dir: &Path, key: &str, extras: &Extras, binary: &[u8]) -> bool {
    write_atomic(dir, &wasm_path(dir, key), &encode_wasm(extras, binary))
}

/// Returns the key under which the objects of this entry belong.
pub fn store(dir: &Path, key: &str, link: &LinkInfo, extras: &Extras, asm: &str) -> Option<String> {
    let digest = match extras.is_empty() {
        true => None,
        false => Some(cacheextras::store(dir, extras)?),
    };
    let mut data = encode_head(link, digest.as_deref(), asm).into_bytes();
    data.extend_from_slice(asm.as_bytes());
    write_atomic(dir, &entry_path(dir, key), &data).then(|| object_key(key, digest.as_deref()))
}

pub fn prune(dir: &Path, cap: u64) {
    let rd = match std::fs::read_dir(objects_dir(dir)) {
        Ok(r) => r,
        Err(_) => return,
    };
    let now = SystemTime::now();
    let mut files: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
    let mut total = 0u64;
    for ent in rd.flatten() {
        let md = match ent.metadata() {
            Ok(m) if m.is_file() => m,
            _ => continue,
        };
        let mtime = md.modified().unwrap_or(now);
        let name = ent.file_name().to_string_lossy().to_string();
        if name.starts_with(".tmp-") {
            if now.duration_since(mtime).unwrap_or_default() > STALE_TMP {
                let _ = std::fs::remove_file(ent.path());
            }
            continue;
        }
        total += md.len();
        files.push((mtime, md.len(), ent.path()));
    }
    if total <= cap {
        return;
    }
    files.sort();
    let goal = cap / 10 * 8;
    for (_, len, path) in files {
        if total <= goal {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(len);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(tag: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let d = std::env::temp_dir().join(format!("firn-cache-{}-{}-{}", tag, std::process::id(), nonce));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn entry(text: &str) -> Entry {
        Entry {
            link: LinkInfo {
                kernel: true,
                statics: false,
                libs: vec!["c".to_string(), "m".to_string()],
                exports: vec!["f".to_string()],
            },
            asm: text.to_string(),
        }
    }

    #[test]
    fn roundtrip_keeps_link_info_and_text() {
        let d = tmpdir("rt");
        let e = entry("line1\n---\nline2\n");
        assert!(store(&d, "k1", &e.link, &Extras::default(), &e.asm).is_some());
        let got = lookup(&d, "k1").unwrap();
        assert_eq!(got.asm, e.asm);
        assert_eq!(got.link, e.link);
        assert!(lookup(&d, "k2").is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn corrupted_entry_is_a_miss() {
        let d = tmpdir("bad");
        let e = entry("hello world\n");
        assert!(store(&d, "k1", &e.link, &Extras::default(), &e.asm).is_some());
        let p = entry_path(&d, "k1");
        let mut b = std::fs::read(&p).unwrap();
        let n = b.len();
        b[n - 3] ^= 1;
        std::fs::write(&p, &b).unwrap();
        assert!(lookup(&d, "k1").is_none());
        std::fs::write(&p, b"garbage").unwrap();
        assert!(lookup(&d, "k1").is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn prune_removes_oldest_first() {
        let d = tmpdir("prune");
        for i in 0..6 {
            let e = entry(&"x".repeat(1000));
            assert!(store(&d, &format!("k{}", i), &e.link, &Extras::default(), &e.asm).is_some());
            std::thread::sleep(Duration::from_millis(20));
        }
        let one = std::fs::metadata(entry_path(&d, "k0")).unwrap().len();
        prune(&d, one * 3);
        assert!(lookup(&d, "k5").is_some());
        assert!(lookup(&d, "k0").is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn concurrent_stores_never_expose_partial_entries() {
        let d = tmpdir("conc");
        let text = "y".repeat(200_000);
        let handles: Vec<_> = (0..8)
            .map(|_| {
                let d = d.clone();
                let text = text.clone();
                std::thread::spawn(move || {
                    for _ in 0..20 {
                        let e = entry(&text);
                        assert!(store(&d, "same", &e.link, &Extras::default(), &e.asm).is_some());
                        let got = lookup(&d, "same").unwrap();
                        assert_eq!(got.asm.len(), text.len());
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn head_lookup_reads_link_info_and_asm_on_demand() {
        let d = tmpdir("head");
        let e = entry("body text\n");
        assert!(store(&d, "k1", &e.link, &Extras::default(), &e.asm).is_some());
        let h = lookup_head(&d, "k1").unwrap();
        assert_eq!(h.link, e.link);
        assert_eq!(h.read_asm().unwrap(), e.asm);
        let p = entry_path(&d, "k1");
        let mut b = std::fs::read(&p).unwrap();
        let n = b.len();
        b[n - 2] ^= 1;
        std::fs::write(&p, &b).unwrap();
        let h = lookup_head(&d, "k1").unwrap();
        assert!(h.read_asm().is_none());
        b.pop();
        std::fs::write(&p, &b).unwrap();
        assert!(lookup_head(&d, "k1").is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn object_roundtrip_needs_entry_and_matching_id() {
        let d = tmpdir("obj");
        let slot = Slot { dir: d.clone(), key: "k1".to_string(), objects: "k1".to_string() };
        let obj = vec![0x7f, b'E', b'L', b'F', 0, 1, 2, 3];
        assert!(!store_object(&slot, "aa", &obj));
        let e = entry("x\n");
        assert!(store(&d, "k1", &e.link, &Extras::default(), &e.asm).is_some());
        assert!(store_object(&slot, "aa", &obj));
        assert_eq!(lookup_object(&slot, "aa").unwrap(), obj);
        assert!(lookup_object(&slot, "bb").is_none());
        let p = object_path(&d, "k1", "aa");
        let mut b = std::fs::read(&p).unwrap();
        let n = b.len();
        b[n - 1] ^= 1;
        std::fs::write(&p, &b).unwrap();
        assert!(lookup_object(&slot, "aa").is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn wasm_roundtrip_and_corruption() {
        let d = tmpdir("wasm");
        let bin = vec![0u8, b'a', b's', b'm', 1, 0, 0, 0, 255, 254];
        assert!(lookup_wasm(&d, "k1").is_none());
        assert!(store_wasm(&d, "k1", &Extras::default(), &bin));
        assert_eq!(lookup_wasm(&d, "k1").unwrap(), bin);
        let p = wasm_path(&d, "k1");
        let mut b = std::fs::read(&p).unwrap();
        let n = b.len();
        b[n - 1] ^= 1;
        std::fs::write(&p, &b).unwrap();
        assert!(lookup_wasm(&d, "k1").is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn wasm_inputs_are_verified_on_lookup() {
        let d = tmpdir("wasmdep");
        let f = d.join("inc.txt");
        std::fs::write(&f, b"one").unwrap();
        let deps = vec![
            Input::File { path: f.display().to_string(), sha: digest_hex(b"one") },
            Input::Env { name: "FIRN_TEST_DEP_UNSET".to_string(), value: None },
            Input::EnvHas { name: "FIRN_TEST_DEP_UNSET".to_string(), set: false },
        ];
        assert!(store_wasm(&d, "k1", &Extras { deps, ..Extras::default() }, b"bin"));
        assert_eq!(lookup_wasm(&d, "k1").unwrap(), b"bin");
        std::fs::write(&f, b"two").unwrap();
        assert!(lookup_wasm(&d, "k1").is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn object_id_depends_on_assembler_text() {
        assert_ne!(object_id("as 2.40"), object_id("as 2.41"));
        assert_eq!(object_id("as 2.40"), object_id("as 2.40"));
    }

    #[test]
    fn key_arguments_ignore_output_and_cache_switch() {
        let a: Vec<String> = ["x.fi", "-o", "out", "--no-cache", "-oother", "--emit=asm"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(key_args(&a), vec!["x.fi", "--emit=asm"]);
    }

    #[test]
    fn a_program_is_named_by_texts_and_probes() {
        let file = |sha: &str| Seen::File { path: "a.fi".into(), sha: sha.into() };
        let probe = |exists| Seen::Probe { path: "b.fi".into(), exists };
        let name = program_key("r", &[file("1"), probe(true)]);
        assert_eq!(name, program_key("r", &[file("1"), probe(true)]));
        for other in [program_key("r", &[file("2"), probe(true)]), program_key("r", &[file("1"), probe(false)]),
                      program_key("s", &[file("1"), probe(true)])] {
            assert_ne!(name, other);
        }
    }
}
