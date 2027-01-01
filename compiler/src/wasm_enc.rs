// SPDX-License-Identifier: MPL-2.0
//! **ROUND WASM — the WebAssembly module, in memory and on disk.**
//!
//! `codegen_wasm.rs` decides WHAT a Firn program becomes in WebAssembly;
//! this file only knows how a WebAssembly module is WRITTEN. It holds the
//! module as plain data (types, imports, functions, table, memory,
//! globals, exports, data) and turns it into two things:
//!
//!   * the binary format (`Module::to_binary`) — that is what a browser
//!     loads, and it is what `firnc --target=wasm32-browser` writes;
//!   * the text format (`Module::to_text`) — that is what
//!     `--emit=asm` writes, so that a person can read the result the same
//!     way `--emit=asm` shows the x86 assembler.
//!
//! ## Why the binary format directly, and not `.wat` plus `wat2wasm`
//!
//! The native backends write assembler TEXT and hand it to `as`/`ld`,
//! because those two tools belong to the machine: every Linux that runs a
//! Firn program has binutils. WebAssembly has no such platform tool —
//! `wat2wasm` is one project's converter (wabt), not part of any browser
//! and not installed where a browser is. Making it a build dependency would
//! add exactly the kind of foreign tool the compiler has avoided so far
//! (no crates, no LLVM). The binary format itself is small and fully
//! specified: LEB128 numbers, eleven section kinds, one byte per opcode.
//! Writing it here costs about as many lines as writing the text would.
//!
//! The text form is not thrown away, though. It is printed from the SAME
//! instruction list, and `tools/wasm/run.sh` feeds it to `wat2wasm` when
//! that tool is present and compares the result with our own binary, octet
//! for octet. An independent assembler that produces the same octets from
//! our text is the strongest check this encoder can get.
//!
//! Nothing in here knows about Firn. It is deliberately the dullest file of
//! the round.

use std::fmt::Write as _;

/// The value types: the four of WebAssembly 1.0 and, since round
/// OPT-GENERAL, `v128` of the SIMD proposal (part of the standard since 2.0,
/// in every current browser).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VT {
    I32,
    I64,
    F32,
    F64,
    V128,
}

impl VT {
    pub fn byte(self) -> u8 {
        match self {
            VT::I32 => 0x7F,
            VT::I64 => 0x7E,
            VT::F32 => 0x7D,
            VT::F64 => 0x7C,
            VT::V128 => 0x7B,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            VT::I32 => "i32",
            VT::I64 => "i64",
            VT::F32 => "f32",
            VT::F64 => "f64",
            VT::V128 => "v128",
        }
    }
}

/// A function signature.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FuncType {
    pub params: Vec<VT>,
    pub results: Vec<VT>,
}

/// A numeric instruction without immediates: opcode and text name travel
/// together, so the binary and the text form can never disagree about which
/// instruction was meant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Num(pub u8, pub &'static str);

/// The instructions behind the `0xFC` prefix that this compiler uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NumFc(pub u32, pub &'static str);

/// A memory access: opcode, name, natural alignment (as a power of two).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mem(pub u8, pub &'static str, pub u32);

/// Round OPT-GENERAL: an instruction behind the `0xFD` (SIMD) prefix --
/// opcode and text name, like `Num`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Simd(pub u32, pub &'static str);

/// A threads/atomics memory instruction behind the `0xFE` prefix:
/// sub-opcode, WAT mnemonic, and natural log2 alignment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AtomicMem(pub u8, pub &'static str, pub u32);

#[derive(Clone, Debug, PartialEq)]
pub enum Ins {
    Unreachable,
    /// `block` with the empty block type — every value in this compiler
    /// travels through locals, so no block ever yields one.
    Block,
    Loop,
    If,
    Else,
    End,
    Br(u32),
    BrIf(u32),
    BrTable(Vec<u32>, u32),
    Return,
    Call(u32),
    /// type index; the table is always table 0
    CallIndirect(u32),
    Drop,
    Select,
    LocalGet(u32),
    LocalSet(u32),
    LocalTee(u32),
    GlobalGet(u32),
    GlobalSet(u32),
    /// memory access with the offset immediate
    Load(Mem, u32),
    Store(Mem, u32),
    MemorySize,
    MemoryGrow,
    MemoryCopy,
    MemoryFill,
    /// `memory.init <data_idx> 0` (`0xFC 0x08`) for passive data segments
    MemoryInit(u32),
    /// `data.drop <data_idx>` (`0xFC 0x09`)
    DataDrop(u32),
    /// `atomic.fence` (`0xFE 0x03 0x00`)
    AtomicFence,
    /// `0xFE` atomic load/store/RMW/cmpxchg/wait/notify with offset immediate
    AtomicMem(AtomicMem, u32),
    I32Const(i32),
    I64Const(i64),
    /// the bit pattern
    F32Const(u32),
    /// the bit pattern
    F64Const(u64),
    Num(Num),
    Fc(NumFc),
    /// Round OPT-GENERAL -- SIMD. A plain one (no immediate).
    SimdOp(Simd),
    /// ... with a lane index (`extract_lane`, `replace_lane`)
    SimdLane(Simd, u8),
    /// ... a memory access: natural alignment (power of two), offset
    SimdMem(Simd, u32, u32),
    /// ... a memory access of one lane: alignment, offset, lane
    /// (`__v128_store64` of TEMPO 7)
    SimdMemLane(Simd, u32, u32, u8),
    /// `v128.const`, the sixteen octets
    V128Const([u8; 16]),
    /// `i8x16.shuffle` with its sixteen lane indices (0..31)
    Shuffle([u8; 16]),
    /// `select` with a type: needed for `v128`
    SelectT(VT),
}

// ------------------------------------------------------------- opcodes

pub const I32_EQZ: Num = Num(0x45, "i32.eqz");
pub const I32_EQ: Num = Num(0x46, "i32.eq");
pub const I32_NE: Num = Num(0x47, "i32.ne");
pub const I32_LT_S: Num = Num(0x48, "i32.lt_s");
pub const I32_LT_U: Num = Num(0x49, "i32.lt_u");
pub const I32_GT_S: Num = Num(0x4A, "i32.gt_s");
pub const I32_GT_U: Num = Num(0x4B, "i32.gt_u");
pub const I32_LE_S: Num = Num(0x4C, "i32.le_s");
pub const I32_LE_U: Num = Num(0x4D, "i32.le_u");
pub const I32_GE_S: Num = Num(0x4E, "i32.ge_s");
pub const I32_GE_U: Num = Num(0x4F, "i32.ge_u");
pub const I64_EQZ: Num = Num(0x50, "i64.eqz");
pub const I64_EQ: Num = Num(0x51, "i64.eq");
pub const I64_NE: Num = Num(0x52, "i64.ne");
pub const I64_LT_S: Num = Num(0x53, "i64.lt_s");
pub const I64_LT_U: Num = Num(0x54, "i64.lt_u");
pub const I64_GT_S: Num = Num(0x55, "i64.gt_s");
pub const I64_GT_U: Num = Num(0x56, "i64.gt_u");
pub const I64_LE_S: Num = Num(0x57, "i64.le_s");
pub const I64_LE_U: Num = Num(0x58, "i64.le_u");
pub const I64_GE_S: Num = Num(0x59, "i64.ge_s");
pub const I64_GE_U: Num = Num(0x5A, "i64.ge_u");
pub const F32_EQ: Num = Num(0x5B, "f32.eq");
pub const F32_NE: Num = Num(0x5C, "f32.ne");
pub const F32_LT: Num = Num(0x5D, "f32.lt");
pub const F32_GT: Num = Num(0x5E, "f32.gt");
pub const F32_LE: Num = Num(0x5F, "f32.le");
pub const F32_GE: Num = Num(0x60, "f32.ge");
pub const F64_EQ: Num = Num(0x61, "f64.eq");
pub const F64_NE: Num = Num(0x62, "f64.ne");
pub const F64_LT: Num = Num(0x63, "f64.lt");
pub const F64_GT: Num = Num(0x64, "f64.gt");
pub const F64_LE: Num = Num(0x65, "f64.le");
pub const F64_GE: Num = Num(0x66, "f64.ge");
pub const I32_ADD: Num = Num(0x6A, "i32.add");
pub const I32_SUB: Num = Num(0x6B, "i32.sub");
pub const I32_MUL: Num = Num(0x6C, "i32.mul");
pub const I32_DIV_S: Num = Num(0x6D, "i32.div_s");
pub const I32_DIV_U: Num = Num(0x6E, "i32.div_u");
pub const I32_REM_S: Num = Num(0x6F, "i32.rem_s");
pub const I32_REM_U: Num = Num(0x70, "i32.rem_u");
pub const I32_AND: Num = Num(0x71, "i32.and");
pub const I32_OR: Num = Num(0x72, "i32.or");
pub const I32_XOR: Num = Num(0x73, "i32.xor");
pub const I32_SHL: Num = Num(0x74, "i32.shl");
pub const I32_SHR_S: Num = Num(0x75, "i32.shr_s");
pub const I32_SHR_U: Num = Num(0x76, "i32.shr_u");
pub const I64_CLZ: Num = Num(0x79, "i64.clz");
pub const I64_CTZ: Num = Num(0x7A, "i64.ctz");
pub const I64_ADD: Num = Num(0x7C, "i64.add");
pub const I64_SUB: Num = Num(0x7D, "i64.sub");
pub const I64_MUL: Num = Num(0x7E, "i64.mul");
pub const I64_DIV_S: Num = Num(0x7F, "i64.div_s");
pub const I64_DIV_U: Num = Num(0x80, "i64.div_u");
pub const I64_REM_S: Num = Num(0x81, "i64.rem_s");
pub const I64_REM_U: Num = Num(0x82, "i64.rem_u");
pub const I64_AND: Num = Num(0x83, "i64.and");
pub const I64_OR: Num = Num(0x84, "i64.or");
pub const I64_XOR: Num = Num(0x85, "i64.xor");
pub const I64_SHL: Num = Num(0x86, "i64.shl");
pub const I64_SHR_S: Num = Num(0x87, "i64.shr_s");
pub const I64_SHR_U: Num = Num(0x88, "i64.shr_u");
pub const F32_NEG: Num = Num(0x8C, "f32.neg");
pub const F32_SQRT: Num = Num(0x91, "f32.sqrt");
pub const F32_ADD: Num = Num(0x92, "f32.add");
pub const F32_SUB: Num = Num(0x93, "f32.sub");
pub const F32_MUL: Num = Num(0x94, "f32.mul");
pub const F32_DIV: Num = Num(0x95, "f32.div");
pub const F64_NEG: Num = Num(0x9A, "f64.neg");
pub const F64_SQRT: Num = Num(0x9F, "f64.sqrt");
pub const F64_ADD: Num = Num(0xA0, "f64.add");
pub const F64_SUB: Num = Num(0xA1, "f64.sub");
pub const F64_MUL: Num = Num(0xA2, "f64.mul");
pub const F64_DIV: Num = Num(0xA3, "f64.div");
pub const I32_WRAP_I64: Num = Num(0xA7, "i32.wrap_i64");
pub const I64_EXTEND_I32_S: Num = Num(0xAC, "i64.extend_i32_s");
pub const I64_EXTEND_I32_U: Num = Num(0xAD, "i64.extend_i32_u");
pub const F32_CONVERT_I64_S: Num = Num(0xB4, "f32.convert_i64_s");
pub const F32_DEMOTE_F64: Num = Num(0xB6, "f32.demote_f64");
pub const F64_CONVERT_I64_S: Num = Num(0xB9, "f64.convert_i64_s");
pub const F64_PROMOTE_F32: Num = Num(0xBB, "f64.promote_f32");
pub const I32_REINTERPRET_F32: Num = Num(0xBC, "i32.reinterpret_f32");
pub const I64_REINTERPRET_F64: Num = Num(0xBD, "i64.reinterpret_f64");
pub const F32_REINTERPRET_I32: Num = Num(0xBE, "f32.reinterpret_i32");
pub const F64_REINTERPRET_I64: Num = Num(0xBF, "f64.reinterpret_i64");
pub const I32_EXTEND8_S: Num = Num(0xC0, "i32.extend8_s");
pub const I32_EXTEND16_S: Num = Num(0xC1, "i32.extend16_s");
pub const I64_EXTEND8_S: Num = Num(0xC2, "i64.extend8_s");
pub const I64_EXTEND16_S: Num = Num(0xC3, "i64.extend16_s");
pub const I64_EXTEND32_S: Num = Num(0xC4, "i64.extend32_s");

pub const I64_TRUNC_SAT_F32_S: NumFc = NumFc(4, "i64.trunc_sat_f32_s");
pub const I64_TRUNC_SAT_F64_S: NumFc = NumFc(6, "i64.trunc_sat_f64_s");

pub const I32_LOAD: Mem = Mem(0x28, "i32.load", 2);
pub const I64_LOAD: Mem = Mem(0x29, "i64.load", 3);
pub const F32_LOAD: Mem = Mem(0x2A, "f32.load", 2);
pub const F64_LOAD: Mem = Mem(0x2B, "f64.load", 3);
pub const I32_LOAD8_S: Mem = Mem(0x2C, "i32.load8_s", 0);
pub const I32_LOAD8_U: Mem = Mem(0x2D, "i32.load8_u", 0);
pub const I32_LOAD16_S: Mem = Mem(0x2E, "i32.load16_s", 1);
pub const I32_LOAD16_U: Mem = Mem(0x2F, "i32.load16_u", 1);
pub const I32_STORE: Mem = Mem(0x36, "i32.store", 2);
pub const I64_STORE: Mem = Mem(0x37, "i64.store", 3);
pub const F32_STORE: Mem = Mem(0x38, "f32.store", 2);
pub const F64_STORE: Mem = Mem(0x39, "f64.store", 3);
pub const I32_STORE8: Mem = Mem(0x3A, "i32.store8", 0);
pub const I32_STORE16: Mem = Mem(0x3B, "i32.store16", 1);

// ------------------------------------------------------------- the module

pub struct Import {
    pub module: String,
    pub name: String,
    pub ty: u32,
    /// the name the text form gives the function (`$...`)
    pub sym: String,
}

pub struct Func {
    pub ty: u32,
    /// the locals AFTER the parameters, in index order
    pub locals: Vec<VT>,
    pub body: Vec<Ins>,
    /// the name the text form and the name section give the function
    pub sym: String,
}

pub struct Global {
    pub vt: VT,
    pub mutable: bool,
    pub init: i64,
    pub sym: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ExportKind {
    Func,
    Memory,
}

pub struct Export {
    pub name: String,
    pub kind: ExportKind,
    pub index: u32,
}

#[derive(Default)]
pub struct Module {
    pub types: Vec<FuncType>,
    pub imports: Vec<Import>,
    pub funcs: Vec<Func>,
    /// function indices in the table, starting at table index `table_base`
    pub table: Vec<u32>,
    /// table index of the first entry of `table`; everything below is null
    pub table_base: u32,
    pub memory_pages: u32,
    /// optional upper bound on memory pages (required when `memory_shared` is set)
    pub memory_max_pages: Option<u32>,
    /// emit a shared memory (WebAssembly threads proposal, limits flag bit 1)
    pub memory_shared: bool,
    /// when `Some((module, name))`, import memory 0 instead of defining section 5
    pub memory_import: Option<(String, String)>,
    pub globals: Vec<Global>,
    pub exports: Vec<Export>,
    /// data segments: (address, octets); address is ignored when `passive_data` is set
    pub data: Vec<(u32, Vec<u8>)>,
    /// emit passive data segments (plus DataCount section 12) so worker instantiation
    /// never overwrites live shared memory
    pub passive_data: bool,
    /// extra custom sections `(name, payload)` written after data
    pub custom_sections: Vec<(String, Vec<u8>)>,
    /// write the `name` custom section (function names for stack traces)
    pub names: bool,
}

impl Module {
    /// The index of a signature, adding it if it is new. Signatures are
    /// shared: `call_indirect` compares them STRUCTURALLY anyway, and one
    /// entry per shape keeps the type section short.
    pub fn type_index(&mut self, t: FuncType) -> u32 {
        if let Some(i) = self.types.iter().position(|x| *x == t) {
            return i as u32;
        }
        self.types.push(t);
        (self.types.len() - 1) as u32
    }

    /// The function index of the `k`-th defined function.
    pub fn func_index(&self, k: usize) -> u32 {
        (self.imports.len() + k) as u32
    }

    fn table_size(&self) -> u32 {
        self.table_base + self.table.len() as u32
    }

    // ------------------------------------------------------ binary format

    pub fn to_binary(&self) -> Vec<u8> {
        let mut out: Vec<u8> = vec![0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00];
        // 1 type
        let mut s = Vec::new();
        uleb(&mut s, self.types.len() as u64);
        for t in &self.types {
            s.push(0x60);
            uleb(&mut s, t.params.len() as u64);
            for p in &t.params {
                s.push(p.byte());
            }
            uleb(&mut s, t.results.len() as u64);
            for r in &t.results {
                s.push(r.byte());
            }
        }
        section(&mut out, 1, &s);
        // 2 import
        let mem_imp = self.memory_import.as_ref();
        if !self.imports.is_empty() || mem_imp.is_some() {
            let mut s = Vec::new();
            uleb(&mut s, (self.imports.len() + usize::from(mem_imp.is_some())) as u64);
            for im in &self.imports {
                name(&mut s, &im.module);
                name(&mut s, &im.name);
                s.push(0x00);
                uleb(&mut s, im.ty as u64);
            }
            if let Some((mmod, mname)) = mem_imp {
                name(&mut s, mmod);
                name(&mut s, mname);
                s.push(0x02);
                encode_mem_limits(&mut s, self.memory_pages, self.memory_max_pages, self.memory_shared);
            }
            section(&mut out, 2, &s);
        }
        // 3 function
        let mut s = Vec::new();
        uleb(&mut s, self.funcs.len() as u64);
        for f in &self.funcs {
            uleb(&mut s, f.ty as u64);
        }
        section(&mut out, 3, &s);
        // 4 table
        let mut s = Vec::new();
        uleb(&mut s, 1);
        s.push(0x70);
        s.push(0x00);
        uleb(&mut s, self.table_size() as u64);
        section(&mut out, 4, &s);
        // 5 memory (omitted when memory 0 comes from section 2)
        if mem_imp.is_none() {
            let mut s = Vec::new();
            uleb(&mut s, 1);
            encode_mem_limits(&mut s, self.memory_pages, self.memory_max_pages, self.memory_shared);
            section(&mut out, 5, &s);
        }
        // 6 global
        if !self.globals.is_empty() {
            let mut s = Vec::new();
            uleb(&mut s, self.globals.len() as u64);
            for g in &self.globals {
                s.push(g.vt.byte());
                s.push(if g.mutable { 0x01 } else { 0x00 });
                match g.vt {
                    VT::I64 => {
                        s.push(0x42);
                        sleb(&mut s, g.init);
                    }
                    _ => {
                        s.push(0x41);
                        sleb(&mut s, g.init as i32 as i64);
                    }
                }
                s.push(0x0B);
            }
            section(&mut out, 6, &s);
        }
        // 7 export
        let mut s = Vec::new();
        uleb(&mut s, self.exports.len() as u64);
        for e in &self.exports {
            name(&mut s, &e.name);
            s.push(match e.kind {
                ExportKind::Func => 0x00,
                ExportKind::Memory => 0x02,
            });
            uleb(&mut s, e.index as u64);
        }
        section(&mut out, 7, &s);
        // 9 element
        if !self.table.is_empty() {
            let mut s = Vec::new();
            uleb(&mut s, 1);
            s.push(0x00);
            s.push(0x41);
            sleb(&mut s, self.table_base as i64);
            s.push(0x0B);
            uleb(&mut s, self.table.len() as u64);
            for f in &self.table {
                uleb(&mut s, *f as u64);
            }
            section(&mut out, 9, &s);
        }
        // 12 datacount (must precede section 10 whenever memory.init/data.drop appear)
        if self.passive_data && !self.data.is_empty() {
            let mut s = Vec::new();
            uleb(&mut s, self.data.len() as u64);
            section(&mut out, 12, &s);
        }
        // 10 code
        let mut s = Vec::new();
        uleb(&mut s, self.funcs.len() as u64);
        for f in &self.funcs {
            let mut b = Vec::new();
            let runs = local_runs(&f.locals);
            uleb(&mut b, runs.len() as u64);
            for (n, t) in &runs {
                uleb(&mut b, *n as u64);
                b.push(t.byte());
            }
            for i in &f.body {
                encode(&mut b, i);
            }
            b.push(0x0B);
            uleb(&mut s, b.len() as u64);
            s.extend_from_slice(&b);
        }
        section(&mut out, 10, &s);
        // 11 data
        if !self.data.is_empty() {
            let mut s = Vec::new();
            uleb(&mut s, self.data.len() as u64);
            for (addr, bytes) in &self.data {
                if self.passive_data {
                    s.push(0x01);
                } else {
                    s.push(0x00);
                    s.push(0x41);
                    sleb(&mut s, *addr as i32 as i64);
                    s.push(0x0B);
                }
                uleb(&mut s, bytes.len() as u64);
                s.extend_from_slice(bytes);
            }
            section(&mut out, 11, &s);
        }
        for (cname, payload) in &self.custom_sections {
            let mut s = Vec::new();
            name(&mut s, cname);
            s.extend_from_slice(payload);
            section(&mut out, 0, &s);
        }
        // custom "name": function names, so that a trap in the browser
        // names the Firn function it happened in.
        if self.names {
            let mut sub = Vec::new();
            let n = self.imports.len() + self.funcs.len();
            uleb(&mut sub, n as u64);
            for (i, im) in self.imports.iter().enumerate() {
                uleb(&mut sub, i as u64);
                name(&mut sub, &im.sym);
            }
            for (k, f) in self.funcs.iter().enumerate() {
                uleb(&mut sub, (self.imports.len() + k) as u64);
                name(&mut sub, &f.sym);
            }
            let mut s = Vec::new();
            name(&mut s, "name");
            s.push(1);
            uleb(&mut s, sub.len() as u64);
            s.extend_from_slice(&sub);
            section(&mut out, 0, &s);
        }
        out
    }

    // --------------------------------------------------------- text format

    /// The text format. Flat instructions, one per line, indented by the
    /// nesting depth — the same shape `wasm2wat` prints, so the two can be
    /// compared by eye.
    pub fn to_text(&self) -> String {
        let mut o = String::new();
        let _ = writeln!(o, "(module");
        for (i, t) in self.types.iter().enumerate() {
            let _ = write!(o, "  (type (;{};) (func", i);
            if !t.params.is_empty() {
                let _ = write!(o, " (param");
                for p in &t.params {
                    let _ = write!(o, " {}", p.name());
                }
                let _ = write!(o, ")");
            }
            if !t.results.is_empty() {
                let _ = write!(o, " (result");
                for r in &t.results {
                    let _ = write!(o, " {}", r.name());
                }
                let _ = write!(o, ")");
            }
            let _ = writeln!(o, "))");
        }
        for im in &self.imports {
            let _ = writeln!(
                o,
                "  (import \"{}\" \"{}\" (func ${} (type {})))",
                im.module, im.name, im.sym, im.ty
            );
        }
        if let Some((mmod, mname)) = &self.memory_import {
            let _ = writeln!(
                o,
                "  (import \"{}\" \"{}\" (memory (;0;) {}))",
                mmod,
                mname,
                text_mem_limits(self.memory_pages, self.memory_max_pages, self.memory_shared)
            );
        }
        let fsym = |idx: u32| -> String {
            let i = idx as usize;
            if i < self.imports.len() {
                self.imports[i].sym.clone()
            } else {
                self.funcs[i - self.imports.len()].sym.clone()
            }
        };
        for f in &self.funcs {
            let _ = writeln!(o, "  (func ${} (type {})", f.sym, f.ty);
            if !f.locals.is_empty() {
                let _ = write!(o, "    (local");
                for l in &f.locals {
                    let _ = write!(o, " {}", l.name());
                }
                let _ = writeln!(o, ")");
            }
            let mut depth = 2usize;
            for i in &f.body {
                if matches!(i, Ins::End | Ins::Else) && depth > 2 {
                    depth -= 1;
                }
                let _ = writeln!(o, "{}{}", "  ".repeat(depth), text_of(i, &self.globals, &fsym));
                if matches!(i, Ins::Block | Ins::Loop | Ins::If | Ins::Else) {
                    depth += 1;
                }
            }
            let _ = writeln!(o, "  )");
        }
        let _ = writeln!(o, "  (table (;0;) {} funcref)", self.table_size());
        if self.memory_import.is_none() {
            let _ = writeln!(
                o,
                "  (memory (;0;) {})",
                text_mem_limits(self.memory_pages, self.memory_max_pages, self.memory_shared)
            );
        }
        for g in &self.globals {
            let init = match g.vt {
                VT::I64 => format!("(i64.const {})", g.init),
                _ => format!("(i32.const {})", g.init as i32),
            };
            if g.mutable {
                let _ = writeln!(o, "  (global ${} (mut {}) {})", g.sym, g.vt.name(), init);
            } else {
                let _ = writeln!(o, "  (global ${} {} {})", g.sym, g.vt.name(), init);
            }
        }
        for e in &self.exports {
            let what = match e.kind {
                ExportKind::Func => format!("(func ${})", fsym(e.index)),
                ExportKind::Memory => "(memory 0)".to_string(),
            };
            let _ = writeln!(o, "  (export \"{}\" {})", e.name, what);
        }
        if !self.table.is_empty() {
            let _ = write!(o, "  (elem (i32.const {}) func", self.table_base);
            for f in &self.table {
                let _ = write!(o, " ${}", fsym(*f));
            }
            let _ = writeln!(o, ")");
        }
        for (addr, bytes) in &self.data {
            if self.passive_data {
                let _ = write!(o, "  (data \"");
            } else {
                let _ = write!(o, "  (data (i32.const {}) \"", *addr as i32);
            }
            for b in bytes {
                let c = *b;
                if (0x20..0x7F).contains(&c) && c != b'"' && c != b'\\' {
                    o.push(c as char);
                } else {
                    let _ = write!(o, "\\{:02x}", c);
                }
            }
            let _ = writeln!(o, "\")");
        }
        let _ = writeln!(o, ")");
        o
    }
}

/// Consecutive locals of the same type form one entry of the local
/// declaration — `wat2wasm` groups them exactly this way, which is what
/// makes the octet comparison with it possible at all.
fn local_runs(ls: &[VT]) -> Vec<(u32, VT)> {
    let mut runs: Vec<(u32, VT)> = Vec::new();
    for l in ls {
        match runs.last_mut() {
            Some((n, t)) if *t == *l => *n += 1,
            _ => runs.push((1, *l)),
        }
    }
    runs
}

fn text_of(i: &Ins, globals: &[Global], fsym: &dyn Fn(u32) -> String) -> String {
    match i {
        Ins::Unreachable => "unreachable".into(),
        Ins::Block => "block".into(),
        Ins::Loop => "loop".into(),
        Ins::If => "if".into(),
        Ins::Else => "else".into(),
        Ins::End => "end".into(),
        Ins::Br(l) => format!("br {}", l),
        Ins::BrIf(l) => format!("br_if {}", l),
        Ins::BrTable(ls, d) => {
            let mut s = "br_table".to_string();
            for l in ls {
                let _ = write!(s, " {}", l);
            }
            let _ = write!(s, " {}", d);
            s
        }
        Ins::Return => "return".into(),
        Ins::Call(f) => format!("call ${}", fsym(*f)),
        Ins::CallIndirect(t) => format!("call_indirect (type {})", t),
        Ins::Drop => "drop".into(),
        Ins::Select => "select".into(),
        Ins::LocalGet(l) => format!("local.get {}", l),
        Ins::LocalSet(l) => format!("local.set {}", l),
        Ins::LocalTee(l) => format!("local.tee {}", l),
        Ins::GlobalGet(g) => format!("global.get ${}", globals[*g as usize].sym),
        Ins::GlobalSet(g) => format!("global.set ${}", globals[*g as usize].sym),
        Ins::Load(m, off) | Ins::Store(m, off) => {
            if *off == 0 {
                m.1.to_string()
            } else {
                format!("{} offset={}", m.1, off)
            }
        }
        Ins::MemorySize => "memory.size".into(),
        Ins::MemoryGrow => "memory.grow".into(),
        Ins::MemoryCopy => "memory.copy".into(),
        Ins::MemoryFill => "memory.fill".into(),
        Ins::MemoryInit(seg) => format!("memory.init {}", seg),
        Ins::DataDrop(seg) => format!("data.drop {}", seg),
        Ins::AtomicFence => "atomic.fence".into(),
        Ins::AtomicMem(op, off) => {
            if *off == 0 {
                op.1.to_string()
            } else {
                format!("{} offset={}", op.1, off)
            }
        }
        Ins::I32Const(v) => format!("i32.const {}", v),
        Ins::I64Const(v) => format!("i64.const {}", v),
        // The text form writes a float constant as its exact bit pattern in
        // hexadecimal float notation, so that no decimal rounding can creep
        // in between our binary and `wat2wasm`'s.
        Ins::F32Const(b) => format!("f32.const {}", hexfloat32(*b)),
        Ins::F64Const(b) => format!("f64.const {}", hexfloat64(*b)),
        Ins::Num(n) => n.1.to_string(),
        Ins::Fc(n) => n.1.to_string(),
        Ins::SimdOp(n) => n.1.to_string(),
        Ins::SimdLane(n, l) => format!("{} {}", n.1, l),
        Ins::SimdMem(n, _, off) => {
            if *off == 0 {
                n.1.to_string()
            } else {
                format!("{} offset={}", n.1, off)
            }
        }
        Ins::SimdMemLane(n, _, off, l) => {
            if *off == 0 {
                format!("{} {}", n.1, l)
            } else {
                format!("{} offset={} {}", n.1, off, l)
            }
        }
        Ins::V128Const(b) => {
            let mut s = "v128.const i8x16".to_string();
            for x in b {
                let _ = write!(s, " {}", x);
            }
            s
        }
        Ins::Shuffle(b) => {
            let mut s = "i8x16.shuffle".to_string();
            for x in b {
                let _ = write!(s, " {}", x);
            }
            s
        }
        Ins::SelectT(t) => format!("select (result {})", t.name()),
    }
}

/// `f64` bit pattern -> exact WAT spelling (hex float, `nan:0x...`, `inf`).
fn hexfloat64(b: u64) -> String {
    let sign = if b >> 63 != 0 { "-" } else { "" };
    let exp = ((b >> 52) & 0x7FF) as i64;
    let man = b & 0x000F_FFFF_FFFF_FFFF;
    if exp == 0x7FF {
        if man == 0 {
            return format!("{}inf", sign);
        }
        return format!("{}nan:0x{:x}", sign, man);
    }
    if exp == 0 {
        if man == 0 {
            return format!("{}0x0p+0", sign);
        }
        return format!("{}0x0.{:013x}p-1022", sign, man);
    }
    format!("{}0x1.{:013x}p{:+}", sign, man, exp - 1023)
}

/// `f32` bit pattern -> exact WAT spelling.
fn hexfloat32(b: u32) -> String {
    let sign = if b >> 31 != 0 { "-" } else { "" };
    let exp = ((b >> 23) & 0xFF) as i64;
    let man = b & 0x007F_FFFF;
    if exp == 0xFF {
        if man == 0 {
            return format!("{}inf", sign);
        }
        return format!("{}nan:0x{:x}", sign, man);
    }
    // 23 mantissa bits, shifted up by one to make six whole hex digits.
    if exp == 0 {
        if man == 0 {
            return format!("{}0x0p+0", sign);
        }
        return format!("{}0x0.{:06x}p-126", sign, man << 1);
    }
    format!("{}0x1.{:06x}p{:+}", sign, man << 1, exp - 127)
}

// ----------------------------------------------------------- encoding

pub fn uleb(out: &mut Vec<u8>, mut v: u64) {
    loop {
        let byte = (v & 0x7F) as u8;
        v >>= 7;
        if v == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

pub fn sleb(out: &mut Vec<u8>, mut v: i64) {
    loop {
        let byte = (v & 0x7F) as u8;
        v >>= 7;
        let done = (v == 0 && byte & 0x40 == 0) || (v == -1 && byte & 0x40 != 0);
        if done {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

fn encode_mem_limits(out: &mut Vec<u8>, min: u32, max: Option<u32>, shared: bool) {
    // WebAssembly threads spec: shared memory requires a maximum (flags = 0x03).
    match (max, shared) {
        (Some(mx), true) => {
            out.push(0x03);
            uleb(out, min as u64);
            uleb(out, mx as u64);
        }
        (None, true) => {
            out.push(0x03);
            uleb(out, min as u64);
            uleb(out, min.max(1) as u64);
        }
        (Some(mx), false) => {
            out.push(0x01);
            uleb(out, min as u64);
            uleb(out, mx as u64);
        }
        (None, false) => {
            out.push(0x00);
            uleb(out, min as u64);
        }
    }
}

fn text_mem_limits(min: u32, max: Option<u32>, shared: bool) -> String {
    match (max, shared) {
        (Some(mx), true) => format!("{} {} shared", min, mx),
        (None, true) => format!("{} {} shared", min, min.max(1)),
        (Some(mx), false) => format!("{} {}", min, mx),
        (None, false) => format!("{}", min),
    }
}

fn name(out: &mut Vec<u8>, s: &str) {
    uleb(out, s.len() as u64);
    out.extend_from_slice(s.as_bytes());
}

fn section(out: &mut Vec<u8>, id: u8, body: &[u8]) {
    out.push(id);
    uleb(out, body.len() as u64);
    out.extend_from_slice(body);
}

fn encode(b: &mut Vec<u8>, i: &Ins) {
    match i {
        Ins::Unreachable => b.push(0x00),
        Ins::Block => b.extend_from_slice(&[0x02, 0x40]),
        Ins::Loop => b.extend_from_slice(&[0x03, 0x40]),
        Ins::If => b.extend_from_slice(&[0x04, 0x40]),
        Ins::Else => b.push(0x05),
        Ins::End => b.push(0x0B),
        Ins::Br(l) => {
            b.push(0x0C);
            uleb(b, *l as u64);
        }
        Ins::BrIf(l) => {
            b.push(0x0D);
            uleb(b, *l as u64);
        }
        Ins::BrTable(ls, d) => {
            b.push(0x0E);
            uleb(b, ls.len() as u64);
            for l in ls {
                uleb(b, *l as u64);
            }
            uleb(b, *d as u64);
        }
        Ins::Return => b.push(0x0F),
        Ins::Call(f) => {
            b.push(0x10);
            uleb(b, *f as u64);
        }
        Ins::CallIndirect(t) => {
            b.push(0x11);
            uleb(b, *t as u64);
            b.push(0x00);
        }
        Ins::Drop => b.push(0x1A),
        Ins::Select => b.push(0x1B),
        Ins::LocalGet(l) => {
            b.push(0x20);
            uleb(b, *l as u64);
        }
        Ins::LocalSet(l) => {
            b.push(0x21);
            uleb(b, *l as u64);
        }
        Ins::LocalTee(l) => {
            b.push(0x22);
            uleb(b, *l as u64);
        }
        Ins::GlobalGet(g) => {
            b.push(0x23);
            uleb(b, *g as u64);
        }
        Ins::GlobalSet(g) => {
            b.push(0x24);
            uleb(b, *g as u64);
        }
        Ins::Load(m, off) | Ins::Store(m, off) => {
            b.push(m.0);
            uleb(b, m.2 as u64);
            uleb(b, *off as u64);
        }
        Ins::MemorySize => b.extend_from_slice(&[0x3F, 0x00]),
        Ins::MemoryGrow => b.extend_from_slice(&[0x40, 0x00]),
        Ins::MemoryCopy => {
            b.push(0xFC);
            uleb(b, 10);
            b.extend_from_slice(&[0x00, 0x00]);
        }
        Ins::MemoryFill => {
            b.push(0xFC);
            uleb(b, 11);
            b.push(0x00);
        }
        Ins::MemoryInit(seg) => {
            b.push(0xFC);
            uleb(b, 8);
            uleb(b, *seg as u64);
            b.push(0x00);
        }
        Ins::DataDrop(seg) => {
            b.push(0xFC);
            uleb(b, 9);
            uleb(b, *seg as u64);
        }
        Ins::AtomicFence => {
            b.extend_from_slice(&[0xFE, 0x03, 0x00]);
        }
        Ins::AtomicMem(op, off) => {
            b.push(0xFE);
            uleb(b, op.0 as u64);
            uleb(b, op.2 as u64);
            uleb(b, *off as u64);
        }
        Ins::I32Const(v) => {
            b.push(0x41);
            sleb(b, *v as i64);
        }
        Ins::I64Const(v) => {
            b.push(0x42);
            sleb(b, *v);
        }
        Ins::F32Const(bits) => {
            b.push(0x43);
            b.extend_from_slice(&bits.to_le_bytes());
        }
        Ins::F64Const(bits) => {
            b.push(0x44);
            b.extend_from_slice(&bits.to_le_bytes());
        }
        Ins::Num(n) => b.push(n.0),
        Ins::Fc(n) => {
            b.push(0xFC);
            uleb(b, n.0 as u64);
        }
        Ins::SimdOp(n) => {
            b.push(0xFD);
            uleb(b, n.0 as u64);
        }
        Ins::SimdLane(n, l) => {
            b.push(0xFD);
            uleb(b, n.0 as u64);
            b.push(*l);
        }
        Ins::SimdMem(n, align, off) => {
            b.push(0xFD);
            uleb(b, n.0 as u64);
            uleb(b, *align as u64);
            uleb(b, *off as u64);
        }
        Ins::SimdMemLane(n, align, off, l) => {
            b.push(0xFD);
            uleb(b, n.0 as u64);
            uleb(b, *align as u64);
            uleb(b, *off as u64);
            b.push(*l);
        }
        Ins::V128Const(x) => {
            b.push(0xFD);
            uleb(b, 0x0C);
            b.extend_from_slice(x);
        }
        Ins::Shuffle(x) => {
            b.push(0xFD);
            uleb(b, 0x0D);
            b.extend_from_slice(x);
        }
        Ins::SelectT(t) => {
            b.push(0x1C);
            b.push(0x01);
            b.push(t.byte());
        }
    }
}

// ------------------------------------------------------- SIMD opcodes
// (the SIMD proposal, final numbering; each one checked against wat2wasm by
// tools/wasm/run.sh, which assembles our text form and compares octets)

pub const V128_LOAD: Simd = Simd(0x00, "v128.load");
pub const V128_STORE: Simd = Simd(0x0B, "v128.store");
pub const I8X16_SWIZZLE: Simd = Simd(0x0E, "i8x16.swizzle");
pub const I64X2_SPLAT: Simd = Simd(0x12, "i64x2.splat");
pub const F32X4_SPLAT: Simd = Simd(0x13, "f32x4.splat");
pub const I16X8_EXTRACT_LANE_U: Simd = Simd(0x19, "i16x8.extract_lane_u");
pub const I32X4_EXTRACT_LANE: Simd = Simd(0x1B, "i32x4.extract_lane");
pub const I32X4_REPLACE_LANE: Simd = Simd(0x1C, "i32x4.replace_lane");
pub const I64X2_EXTRACT_LANE: Simd = Simd(0x1D, "i64x2.extract_lane");
pub const I64X2_REPLACE_LANE: Simd = Simd(0x1E, "i64x2.replace_lane");
pub const I32X4_GT_S: Simd = Simd(0x3B, "i32x4.gt_s");
pub const F32X4_NE: Simd = Simd(0x42, "f32x4.ne");
pub const F32X4_LT: Simd = Simd(0x43, "f32x4.lt");
pub const F32X4_LE: Simd = Simd(0x45, "f32x4.le");
pub const F32X4_GE: Simd = Simd(0x46, "f32x4.ge");
pub const V128_NOT: Simd = Simd(0x4D, "v128.not");
pub const V128_AND: Simd = Simd(0x4E, "v128.and");
pub const V128_ANDNOT: Simd = Simd(0x4F, "v128.andnot");
pub const V128_OR: Simd = Simd(0x50, "v128.or");
pub const V128_XOR: Simd = Simd(0x51, "v128.xor");
pub const V128_BITSELECT: Simd = Simd(0x52, "v128.bitselect");
pub const V128_STORE64_LANE: Simd = Simd(0x5B, "v128.store64_lane");
pub const I8X16_ADD: Simd = Simd(0x6E, "i8x16.add");
pub const I32X4_SHL: Simd = Simd(0xAB, "i32x4.shl");
pub const I32X4_SHR_U: Simd = Simd(0xAD, "i32x4.shr_u");
pub const I32X4_ADD: Simd = Simd(0xAE, "i32x4.add");
pub const I32X4_SUB: Simd = Simd(0xB1, "i32x4.sub");
pub const I64X2_SHL: Simd = Simd(0xCB, "i64x2.shl");
pub const I64X2_SHR_U: Simd = Simd(0xCD, "i64x2.shr_u");
pub const I64X2_ADD: Simd = Simd(0xCE, "i64x2.add");
pub const I64X2_SUB: Simd = Simd(0xD1, "i64x2.sub");
pub const F32X4_ADD: Simd = Simd(0xE4, "f32x4.add");
pub const F32X4_SUB: Simd = Simd(0xE5, "f32x4.sub");
pub const F32X4_MUL: Simd = Simd(0xE6, "f32x4.mul");
pub const I8X16_EQ: Simd = Simd(0x23, "i8x16.eq");
pub const I8X16_BITMASK: Simd = Simd(0x64, "i8x16.bitmask");
pub const I8X16_ADD_SAT_U: Simd = Simd(0x70, "i8x16.add_sat_u");
pub const I8X16_SUB_SAT_U: Simd = Simd(0x73, "i8x16.sub_sat_u");
pub const I8X16_MIN_U: Simd = Simd(0x77, "i8x16.min_u");
pub const I8X16_MAX_U: Simd = Simd(0x79, "i8x16.max_u");
pub const I32X4_BITMASK: Simd = Simd(0xA4, "i32x4.bitmask");
pub const I32X4_MUL: Simd = Simd(0xB5, "i32x4.mul");
pub const I32X4_DOT_I16X8_S: Simd = Simd(0xBA, "i32x4.dot_i16x8_s");
pub const I16X8_SHL: Simd = Simd(0x8B, "i16x8.shl");
pub const I16X8_SHR_S: Simd = Simd(0x8C, "i16x8.shr_s");
pub const I16X8_SHR_U: Simd = Simd(0x8D, "i16x8.shr_u");
pub const I8X16_NARROW_I16X8_U: Simd = Simd(0x66, "i8x16.narrow_i16x8_u");
pub const I16X8_NARROW_I32X4_S: Simd = Simd(0x85, "i16x8.narrow_i32x4_s");
pub const I16X8_ADD: Simd = Simd(0x8E, "i16x8.add");
pub const I16X8_SUB: Simd = Simd(0x91, "i16x8.sub");
pub const I16X8_ADD_SAT_S: Simd = Simd(0x8F, "i16x8.add_sat_s");
pub const I16X8_MUL: Simd = Simd(0x95, "i16x8.mul");
pub const I16X8_EXTADD_PAIRWISE_I8X16_U: Simd = Simd(0x7D, "i16x8.extadd_pairwise_i8x16_u");
pub const I32X4_EXTADD_PAIRWISE_I16X8_U: Simd = Simd(0x7F, "i32x4.extadd_pairwise_i16x8_u");
pub const I32X4_MIN_S: Simd = Simd(0xB6, "i32x4.min_s");
pub const I32X4_MAX_S: Simd = Simd(0xB8, "i32x4.max_s");
pub const F32X4_SQRT: Simd = Simd(0xE3, "f32x4.sqrt");
pub const F32X4_DIV: Simd = Simd(0xE7, "f32x4.div");
pub const F32X4_PMIN: Simd = Simd(0xEA, "f32x4.pmin");
pub const F32X4_PMAX: Simd = Simd(0xEB, "f32x4.pmax");
pub const I32X4_TRUNC_SAT_F32X4_S: Simd = Simd(0xF8, "i32x4.trunc_sat_f32x4_s");
pub const F32X4_CONVERT_I32X4_S: Simd = Simd(0xFA, "f32x4.convert_i32x4_s");


// ---------------------------------------------------- Threads / Atomics (0xFE)
// Standard WebAssembly threads proposal encodings; checked against
// `wat2wasm --enable-threads` and `wasm-validate --enable-threads`.

#[allow(dead_code)]
pub const MEMORY_ATOMIC_NOTIFY: AtomicMem = AtomicMem(0x00, "memory.atomic.notify", 2);
#[allow(dead_code)]
pub const MEMORY_ATOMIC_WAIT32: AtomicMem = AtomicMem(0x01, "memory.atomic.wait32", 2);
#[allow(dead_code)]
pub const MEMORY_ATOMIC_WAIT64: AtomicMem = AtomicMem(0x02, "memory.atomic.wait64", 3);

#[allow(dead_code)]
pub const I32_ATOMIC_LOAD: AtomicMem = AtomicMem(0x10, "i32.atomic.load", 2);
#[allow(dead_code)]
pub const I64_ATOMIC_LOAD: AtomicMem = AtomicMem(0x11, "i64.atomic.load", 3);
#[allow(dead_code)]
pub const I32_ATOMIC_LOAD8_U: AtomicMem = AtomicMem(0x12, "i32.atomic.load8_u", 0);
#[allow(dead_code)]
pub const I32_ATOMIC_LOAD16_U: AtomicMem = AtomicMem(0x13, "i32.atomic.load16_u", 1);
#[allow(dead_code)]
pub const I64_ATOMIC_LOAD8_U: AtomicMem = AtomicMem(0x14, "i64.atomic.load8_u", 0);
#[allow(dead_code)]
pub const I64_ATOMIC_LOAD16_U: AtomicMem = AtomicMem(0x15, "i64.atomic.load16_u", 1);
#[allow(dead_code)]
pub const I64_ATOMIC_LOAD32_U: AtomicMem = AtomicMem(0x16, "i64.atomic.load32_u", 2);

#[allow(dead_code)]
pub const I32_ATOMIC_STORE: AtomicMem = AtomicMem(0x17, "i32.atomic.store", 2);
#[allow(dead_code)]
pub const I64_ATOMIC_STORE: AtomicMem = AtomicMem(0x18, "i64.atomic.store", 3);
#[allow(dead_code)]
pub const I32_ATOMIC_STORE8: AtomicMem = AtomicMem(0x19, "i32.atomic.store8", 0);
#[allow(dead_code)]
pub const I32_ATOMIC_STORE16: AtomicMem = AtomicMem(0x1A, "i32.atomic.store16", 1);
#[allow(dead_code)]
pub const I64_ATOMIC_STORE8: AtomicMem = AtomicMem(0x1B, "i64.atomic.store8", 0);
#[allow(dead_code)]
pub const I64_ATOMIC_STORE16: AtomicMem = AtomicMem(0x1C, "i64.atomic.store16", 1);
#[allow(dead_code)]
pub const I64_ATOMIC_STORE32: AtomicMem = AtomicMem(0x1D, "i64.atomic.store32", 2);

#[allow(dead_code)]
pub const I32_ATOMIC_RMW_ADD: AtomicMem = AtomicMem(0x1E, "i32.atomic.rmw.add", 2);
#[allow(dead_code)]
pub const I64_ATOMIC_RMW_ADD: AtomicMem = AtomicMem(0x1F, "i64.atomic.rmw.add", 3);
#[allow(dead_code)]
pub const I32_ATOMIC_RMW_SUB: AtomicMem = AtomicMem(0x25, "i32.atomic.rmw.sub", 2);
#[allow(dead_code)]
pub const I64_ATOMIC_RMW_SUB: AtomicMem = AtomicMem(0x26, "i64.atomic.rmw.sub", 3);
#[allow(dead_code)]
pub const I32_ATOMIC_RMW_AND: AtomicMem = AtomicMem(0x2C, "i32.atomic.rmw.and", 2);
#[allow(dead_code)]
pub const I64_ATOMIC_RMW_AND: AtomicMem = AtomicMem(0x2D, "i64.atomic.rmw.and", 3);
#[allow(dead_code)]
pub const I32_ATOMIC_RMW_OR: AtomicMem = AtomicMem(0x33, "i32.atomic.rmw.or", 2);
#[allow(dead_code)]
pub const I64_ATOMIC_RMW_OR: AtomicMem = AtomicMem(0x34, "i64.atomic.rmw.or", 3);
#[allow(dead_code)]
pub const I32_ATOMIC_RMW_XOR: AtomicMem = AtomicMem(0x3A, "i32.atomic.rmw.xor", 2);
#[allow(dead_code)]
pub const I64_ATOMIC_RMW_XOR: AtomicMem = AtomicMem(0x3B, "i64.atomic.rmw.xor", 3);
#[allow(dead_code)]
pub const I32_ATOMIC_RMW_XCHG: AtomicMem = AtomicMem(0x41, "i32.atomic.rmw.xchg", 2);
#[allow(dead_code)]
pub const I64_ATOMIC_RMW_XCHG: AtomicMem = AtomicMem(0x42, "i64.atomic.rmw.xchg", 3);
#[allow(dead_code)]
pub const I32_ATOMIC_RMW_CMPXCHG: AtomicMem = AtomicMem(0x48, "i32.atomic.rmw.cmpxchg", 2);
#[allow(dead_code)]
pub const I64_ATOMIC_RMW_CMPXCHG: AtomicMem = AtomicMem(0x49, "i64.atomic.rmw.cmpxchg", 3);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leb128_both_ways_round() {
        let mut v = Vec::new();
        uleb(&mut v, 624485);
        assert_eq!(v, vec![0xE5, 0x8E, 0x26]);
        let mut v = Vec::new();
        sleb(&mut v, -123456);
        assert_eq!(v, vec![0xC0, 0xBB, 0x78]);
        let mut v = Vec::new();
        sleb(&mut v, 63);
        assert_eq!(v, vec![0x3F]);
        let mut v = Vec::new();
        sleb(&mut v, 64);
        assert_eq!(v, vec![0xC0, 0x00]);
        let mut v = Vec::new();
        sleb(&mut v, -64);
        assert_eq!(v, vec![0x40]);
    }

    #[test]
    fn hex_floats_are_exact() {
        assert_eq!(hexfloat64(1.0f64.to_bits()), "0x1.0000000000000p+0");
        assert_eq!(hexfloat64((-2.5f64).to_bits()), "-0x1.4000000000000p+1");
        assert_eq!(hexfloat64(0.0f64.to_bits()), "0x0p+0");
        assert_eq!(hexfloat32(1.0f32.to_bits()), "0x1.000000p+0");
        assert_eq!(hexfloat32(0.5f32.to_bits()), "0x1.000000p-1");
    }

    #[test]
    fn the_smallest_module_has_the_magic_number() {
        let mut m = Module::default();
        let t = m.type_index(FuncType { params: vec![], results: vec![VT::I32] });
        m.funcs.push(Func { ty: t, locals: vec![], body: vec![Ins::I32Const(7)], sym: "f".into() });
        m.memory_pages = 1;
        let b = m.to_binary();
        assert_eq!(&b[0..8], &[0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00]);
    }

    #[test]
    fn atomic_0xfe_encodings_match_spec() {
        let mut b = Vec::new();
        encode(&mut b, &Ins::AtomicMem(MEMORY_ATOMIC_NOTIFY, 0));
        encode(&mut b, &Ins::AtomicMem(MEMORY_ATOMIC_WAIT32, 4));
        encode(&mut b, &Ins::AtomicMem(MEMORY_ATOMIC_WAIT64, 0));
        encode(&mut b, &Ins::AtomicFence);
        encode(&mut b, &Ins::AtomicMem(I32_ATOMIC_LOAD, 0));
        encode(&mut b, &Ins::AtomicMem(I64_ATOMIC_LOAD, 0));
        encode(&mut b, &Ins::AtomicMem(I32_ATOMIC_STORE, 0));
        encode(&mut b, &Ins::AtomicMem(I64_ATOMIC_STORE, 0));
        encode(&mut b, &Ins::AtomicMem(I64_ATOMIC_RMW_ADD, 0));
        encode(&mut b, &Ins::AtomicMem(I64_ATOMIC_RMW_CMPXCHG, 0));
        encode(&mut b, &Ins::MemoryInit(0));
        encode(&mut b, &Ins::DataDrop(0));
        assert_eq!(
            b,
            vec![
                0xFE, 0x00, 0x02, 0x00,
                0xFE, 0x01, 0x02, 0x04,
                0xFE, 0x02, 0x03, 0x00,
                0xFE, 0x03, 0x00,
                0xFE, 0x10, 0x02, 0x00,
                0xFE, 0x11, 0x03, 0x00,
                0xFE, 0x17, 0x02, 0x00,
                0xFE, 0x18, 0x03, 0x00,
                0xFE, 0x1F, 0x03, 0x00,
                0xFE, 0x49, 0x03, 0x00,
                0xFC, 0x08, 0x00, 0x00,
                0xFC, 0x09, 0x00,
            ]
        );
        // Verify remaining sub-word load/store and RMW opcodes emit valid 0xFE prefixes.
        let all = [
            I32_ATOMIC_LOAD8_U, I32_ATOMIC_LOAD16_U, I64_ATOMIC_LOAD8_U, I64_ATOMIC_LOAD16_U, I64_ATOMIC_LOAD32_U,
            I32_ATOMIC_STORE8, I32_ATOMIC_STORE16, I64_ATOMIC_STORE8, I64_ATOMIC_STORE16, I64_ATOMIC_STORE32,
            I32_ATOMIC_RMW_ADD, I32_ATOMIC_RMW_SUB, I64_ATOMIC_RMW_SUB, I32_ATOMIC_RMW_AND, I64_ATOMIC_RMW_AND,
            I32_ATOMIC_RMW_OR, I64_ATOMIC_RMW_OR, I32_ATOMIC_RMW_XOR, I64_ATOMIC_RMW_XOR,
            I32_ATOMIC_RMW_XCHG, I64_ATOMIC_RMW_XCHG, I32_ATOMIC_RMW_CMPXCHG,
        ];
        for op in all {
            let mut v = Vec::new();
            encode(&mut v, &Ins::AtomicMem(op, 0));
            assert_eq!(v, vec![0xFE, op.0, op.2 as u8, 0x00]);
        }
    }

    #[test]
    fn shared_imported_memory_and_passive_data_sections() {
        let mut m = Module::default();
        let t = m.type_index(FuncType { params: vec![], results: vec![] });
        m.funcs.push(Func {
            ty: t,
            locals: vec![],
            body: vec![
                Ins::I32Const(4096),
                Ins::I32Const(0),
                Ins::I32Const(4),
                Ins::MemoryInit(0),
                Ins::DataDrop(0),
                Ins::AtomicFence,
            ],
            sym: "init".into(),
        });
        m.memory_pages = 2;
        m.memory_max_pages = Some(4096);
        m.memory_shared = true;
        m.memory_import = Some(("env".into(), "memory".into()));
        m.passive_data = true;
        m.data.push((4096, b"firn".to_vec()));
        m.exports.push(Export { name: "memory".into(), kind: ExportKind::Memory, index: 0 });
        let bin = m.to_binary();
        // Walk section IDs: no section 5 (imported in 2), section 12 precedes section 10.
        let mut pos = 8;
        let mut ids = Vec::new();
        while pos < bin.len() {
            let id = bin[pos];
            ids.push(id);
            pos += 1;
            let mut sz: usize = 0;
            let mut sh = 0;
            loop {
                let byte = bin[pos];
                pos += 1;
                sz |= ((byte & 0x7F) as usize) << sh;
                if byte & 0x80 == 0 {
                    break;
                }
                sh += 7;
            }
            pos += sz;
        }
        assert_eq!(ids, vec![1, 2, 3, 4, 7, 12, 10, 11]);
        let txt = m.to_text();
        assert!(txt.contains("(import \"env\" \"memory\" (memory (;0;) 2 4096 shared))"));
        assert!(txt.contains("  (data \"firn\")"));
        assert!(txt.contains("memory.init 0"));
        assert!(txt.contains("data.drop 0"));
        assert!(txt.contains("atomic.fence"));
    }
}
