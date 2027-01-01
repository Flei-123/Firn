// SPDX-License-Identifier: MPL-2.0
//! Wire form of the FIR types. The encoded bytes of a `Func` are also its
//! structural identity: the cache keys are digests of them.

use super::wire::{wire_enum, wire_struct};
use crate::fir::{BinOp, Block, CmpOp, FTy, Func, InlinedAt, Inst, Loc, Op, Term, UnOp, WrapSatKind};
use crate::opt::OptStats;
use crate::panic_table::Message;
use crate::simd::SimdKind;

wire_enum!(FTy {
    0 => I8, 1 => I16, 2 => I32, 3 => I64, 4 => U8, 5 => U16, 6 => U32, 7 => U64,
    8 => Bool, 9 => F64, 10 => F32, 11 => V128, 12 => Ptr, 13 => Void, 14 => V256,
});

wire_enum!(BinOp {
    0 => Add, 1 => Sub, 2 => Mul, 3 => Div, 4 => Rem, 5 => And, 6 => Or, 7 => Xor,
    8 => Shl, 9 => Shr, 10 => Rotr32, 11 => Rotl,
});

wire_enum!(WrapSatKind { 0 => Wrap, 1 => Sat });

wire_enum!(CmpOp { 0 => Eq, 1 => Ne, 2 => Lt, 3 => Le, 4 => Gt, 5 => Ge });

wire_enum!(UnOp { 0 => Neg, 1 => Not, 2 => Sqrt, 3 => Bits, 4 => Bswap });

wire_enum!(SimdKind {
    0 => Load, 1 => Store, 2 => Store64, 3 => Zero, 4 => FromU64, 5 => GetU64, 6 => GetU32,
    7 => SetU32, 8 => GetU16, 9 => Xor, 10 => And, 11 => Or, 12 => AndNot, 13 => Add8,
    14 => Add32, 15 => Add64, 16 => Sub32, 17 => Sub64, 18 => AddF32, 19 => SubF32,
    20 => MulF32, 21 => TruncF32I32, 22 => CvtI32F32, 23 => CmpLtF32, 24 => CmpLeF32,
    25 => CmpNltF32, 26 => CmpGt32, 27 => UnpackLo8, 28 => UnpackHi8, 29 => MulLo16,
    30 => Add16, 31 => Sub16, 32 => Srl16, 33 => Packus16, 34 => MinF32, 35 => MaxF32,
    36 => DivF32, 37 => AddF64, 38 => SubF64, 39 => MulF64, 40 => DivF64, 41 => MinU8,
    42 => MaxU8, 43 => MulLo32, 44 => AddSatU8, 45 => SubSatU8, 46 => SqrtF32, 47 => RcpF32,
    48 => RsqrtF32, 49 => ShufF32, 50 => MoveMaskF32, 51 => MoveMask8, 52 => UnpackLo16,
    53 => UnpackHi16, 54 => Packs32, 55 => Packus32, 56 => Packs16, 57 => MinI16,
    58 => MaxI16, 59 => MinI32, 60 => MaxI32, 61 => CmpEq8, 62 => CmpEq16, 63 => MulHi16,
    64 => ShuffleB, 65 => Shuffle32, 66 => AlignR, 67 => UnpackLo32, 68 => UnpackHi32,
    69 => UnpackLo64, 70 => UnpackHi64, 71 => ShlBytes, 72 => ShrBytes, 73 => Shl32,
    74 => Shr32, 75 => Shl64, 76 => Shr64, 77 => Blend16, 78 => AesEnc, 79 => AesEncLast,
    80 => AesDec, 81 => AesDecLast, 82 => AesImc, 83 => AesKeyGenAssist, 84 => Sha256Rnds2,
    85 => Sha256Msg1, 86 => Sha256Msg2, 87 => Pclmul, 88 => Crc32U8, 89 => Crc32U64,
    90 => CpuFeatures, 91 => LoadWide, 92 => StoreWide, 93 => LowU64, 94 => Half,
    95 => MoveMaskF64, 96 => HasAvx2, 97 => ZeroUpper, 98 => Join,
    99 => SadU8, 100 => MaddUbs, 101 => MaddWd, 102 => Ctz64,
    103 => Clz64, 104 => MulHi64,
});

wire_enum!(Op {
    0 => Const(v),
    1 => Bin(op, a, b),
    2 => BinWrapSat { kind, op, a, b },
    3 => Cmp { op, ty, a, b },
    4 => Un(op, a),
    5 => Cast { src, from },
    6 => CheckedBin { op, a, b, msg },
    7 => CheckedDiv { op, a, b, msg_zero, msg_range },
    8 => CheckedCast { src, from, msg },
    9 => CheckedIdx { idx, len, msg },
    10 => CheckedIdxV { idx, len, msg },
    11 => Alloca { size, align },
    12 => Load { addr },
    13 => Store { addr, val },
    14 => PtrAdd { base, off },
    15 => Call { name, args },
    16 => Syscall { args },
    17 => CopyMem { dst, src, size },
    18 => Select { cond, a, b },
    19 => Barrier { val },
    20 => SecureZero { addr, size },
    21 => MemCopy { dst, src, n, esz },
    22 => AtomicAdd { addr, val },
    23 => AtomicCas { addr, erw, new },
    24 => ThreadSpawn { arg, stack, ctid },
    25 => ThreadSelf,
    26 => CallIndirect { target, args },
    27 => VtabAddr { table },
    28 => FnRef { name },
    29 => GlobalAddr { name },
    30 => GcAddr { regs },
    31 => Asm { template, out, in_regs, ins, out_regs, outs, clobber },
    32 => MmioLoad { addr },
    33 => MmioStore { addr, val },
    34 => Phi { incoming },
    35 => Copy { src },
    36 => Simd { kind, args, imm },
});

wire_enum!(Term {
    0 => Br(b),
    1 => BrCond { cond, then_bb, else_bb },
    2 => Switch { val, ty, cases, default },
    3 => Ret(v),
    4 => Unset,
});

wire_struct!(Loc { file, line, col, inl });
wire_struct!(InlinedAt { func, call });
wire_struct!(Inst { dst, ty, op, loc });
wire_struct!(Block { id, insts, term });
wire_struct!(Func {
    name, params, ret, blocks, val_types, secret, constant_time, interrupt, inline_hint,
    loc_stamp, no_coalesce, noalias, inlined,
});
wire_struct!(OptStats {
    folded, removed_insts, removed_blocks, promoted_loads, copies, cse, merged_blocks, inlined,
    removed_checks, hoisted, threaded, strength, phis_folded, promoted_cells,
});

wire_struct!(Message { text, code, unsigned });

#[cfg(test)]
mod tests {
    use super::super::wire::{Reader, Wire};
    use super::*;

    fn sample() -> Func {
        let inst = |dst, op| Inst { dst, ty: FTy::I64, op, loc: Loc { file: 1, line: 9, col: 3, inl: 1 } };
        let mut secret = crate::fx::HashSet::default();
        secret.extend([9u32, 2, 5]);
        Func {
            name: "mod.fn".to_string(),
            params: vec![FTy::Ptr, FTy::V128],
            ret: FTy::Void,
            blocks: vec![Block {
                id: 0,
                insts: vec![
                    inst(Some(1), Op::Const(i128::MIN)),
                    inst(Some(2), Op::Call { name: "g".to_string(), args: vec![1, 300_000] }),
                    inst(None, Op::Phi { incoming: vec![(0, 1), (1, 2)] }),
                ],
                term: Term::Switch { val: 1, ty: FTy::U8, cases: vec![(-1, 4)], default: 0 },
            }],
            val_types: vec![FTy::I64; 3],
            secret,
            constant_time: true,
            interrupt: false,
            inline_hint: Some(false),
            loc_stamp: Loc::NONE,
            no_coalesce: Default::default(),
            noalias: Default::default(),
            inlined: vec![InlinedAt { func: "h".to_string(), call: Loc { file: 0, line: 2, col: 1, inl: 0 } }],
        }
    }

    fn bytes(f: &Func) -> Vec<u8> {
        let mut v = Vec::new();
        f.put(&mut v);
        v
    }

    #[test]
    fn function_round_trips() {
        let data = bytes(&sample());
        let mut r = Reader::new(&data);
        let back = Func::get(&mut r).expect("decode");
        assert!(r.done());
        assert_eq!(bytes(&back), data);
    }

    #[test]
    fn truncated_data_is_rejected() {
        let data = bytes(&sample());
        for n in 0..data.len() {
            assert!(Func::get(&mut Reader::new(&data[..n])).is_none(), "prefix {}", n);
        }
    }
}
