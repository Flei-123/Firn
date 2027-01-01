# compiler/src

Stage 0 Firn compiler (`firnc`), implemented in Rust with zero external crates.

## Entry points
- `main.rs`: CLI driver (`parse_args`, module resolution, build cache, native/WASM emission).
- Frontend: `lexer.rs`, `token_cache.rs` (one lex per module and compilation), `parser.rs`, `modules.rs`, `module_names.rs`, `sema.rs`, `lower.rs`. Token passes behind the lexer: `macros/` (`macro`), `reflect.rs` (`comptime for` over `fields_of[T]`).
- Sugar: `struct_lit.rs` (literal shorthand, `..base`), `foreach.rs` (`for x in ..`), `coalesce.rs` + `optresolve.rs` (`??`, `?.`, `??=`: parsed as markers, rewritten once types are known; firnc1 twin `lib/firnc1/optsugar.fi`). Gates: `tests/700*.fi`, `tests/neg/`.
- Interfaces and generics: `iface.rs` (registry, `impl I for T`, `dyn I`), `iface_default.rs` (default bodies), `iface_generic.rs`
  (contract of generic interface methods), `generic_method.rs` (solves them per call), `sema_generic.rs` + `mono.rs` (templates and instances).
  `const_param.rs` (`const N: usize`), `struct_infer.rs` (arguments of generic struct literals), `temp_ref.rs` (`f(&[1, 2])`),
  `impl_generic.rs` + `iface_instances.rs` (`impl I for Box[T]`). Gates: `tests/76[23]*.fi`, `tests/neg/76[23]*.fi`, `tools/langprobe/generics.probe`.
  - Patterns: one representation for `match` and the forms built on it: `match_parse.rs` -> `match_pattern.rs` -> `match_check.rs` (types each pattern, tuples and structs become constructors) -> `match_cover.rs` (the only exhaustiveness check) -> `lower_match.rs`; `match_shape.rs` says which constructors a type has. `match_seq.rs` holds sequence patterns (type check, coverage by length, lowering). `pattern_stmt.rs` turns `if let`, `while let`, `let .. else`, `let` and `for` heads into a `match`; `match_leave.rs` answers whether an arm leaves. `loop_label.rs` turns loop labels into jump depths. Gates: `tools/langprobe` area `patterns`, `tests/754*.fi`, `tests/neg/754*.fi`, `tests/neg/755*.fi`.
  - Tuples (r364): `tuple_sugar.rs` (assignment and parameter patterns, parser only), `value_eq.rs` (`==`, also behind `x in array` in `membership.rs`). Gates: `tests/7404*.fi`, `tests/7406*.fi`, `tools/tuples/run.sh`.
- Text and `char`: `charlit.rs` + `chartype.rs` (character literals, casts), `holes.rs` (where a literal and an f-string hole end; lexer, parser and prelude ask here), `printany.rs` (`println` of any value), `textloop.rs` (`for c in text`, `lib/std/textiter.fi`). firnc1 twins: `lib/firnc1/{chartype,holes,printany,textloop,loopscan}.fi`. Gates: `tests/752*.fi`, `tests/neg/752*.fi`, `tools/langprobe/text.probe`.
- Keys and small comfort: `opexpand.rs` (`a[i]`, `a[i] = v`, the `std.map` key intrinsics; rounds of `optresolve.rs`), `localfn.rs` (`fn` in `fn`, `_ = e`), `privacy.rs` (`priv`). Twins: `lib/firnc1/indexsugar.fi`, `localfn.fi`, `privacy.fi`. Gates: `tests/764*.fi`, `tests/neg/765*.fi`, `tools/langprobe/keys_and_operators.probe`.
- Optimizer: `opt.rs` and focused pass modules (`mem2reg`, `inlining`, `blockorder/`, `superopt/`, `own/`).
  - Late x86 shaping (`opt_late.rs`): `addrcopy.rs` (address back into the access; several `static` arrays keep only
    their index), `cmpclone.rs` (one compare per branch). Test: `tests/7807_branch_and_address_forms.fi`.
  - Zero cost chains: `closure_spec.rs` (known closures are called directly, before and after inlining), `inline_once.rs`, `threading.rs` + `jumpthread.rs` (known branches). Gate: `tools/chainperf/run.sh`.
  - Inlining: `inline.rs` (embedding, leaves), `inline_local.rs` (size rule, decided per caller: never add a module-wide budget, a build must not depend on module order), `inline_once.rs`.
  - Proofs for `bce`: `rangecheck.rs` with `constbound.rs`, `cmpfacts.rs`, `bitrange.rs`, `monotone.rs`, `tripbound.rs`, `blockfacts.rs` (index checks, same block); loop and function versions:
    `loopver.rs` (with `loopver_offset.rs`), `signver.rs` on top of `region.rs`.
  - Vectoriser: `vectorize.rs` (which loops), `vectorize/ops.rs` (which operations), `vectorize/alias.rs` (memory
    guards), `vectorize/guard.rs` (overflow checks), `vectorize/emit.rs` (the loop), `vectorize/build.rs` (FIR writer). Tests: `tests/773*`.
- Code generators:
  - x86-64: `codegen_x86.rs`, `asm_x86.rs`, `x86enc.rs`; register allocator + register emission path in `regalloc/` (see its README).
  - aarch64: `codegen_a64.rs`, `asm_a64.rs`, `a64enc.rs`, checked arithmetic in `a64checked.rs`; operand folding in `a64fold/`, register allocation in
    `regalloc_a64/`, block order in `a64layout.rs`, passes over the finished text in `a64text/`.
  - SPIR-V compute kernels (`--emit=spirv`, from the typed syntax tree): `spirv/` (see its README).
  - WebAssembly (`--target=wasm32-browser`): `codegen_wasm.rs`, `wasm_enc.rs`, `wasm_rt.rs`, `wasm_threads.rs`, `wasm_cfg.rs`, `wasm_locals.rs`, `wasm_outline.rs`.

## Related tests & docs
- Unit tests: `cargo test --release` (in `compiler/`).
- WASM threads/atomics gate: `bash tools/wasm/test_threads.sh`.
- Full WASM gate: `bash tools/wasm/run.sh`, `bash tools/wasm/webdemo.sh`, `bash tools/wasm/appdemo.sh`.
- Host ABI specification: `docs/wasm-host-abi.md`.
