# firnc1

The second compiler for Firn, written in Firn. It has to accept the same
programs as `compiler/` (firnc0), reject the same ones with the same messages,
and compile itself.

Entry point: `bin/firnc1.fi` (module loader, pipeline, link step). `bin/*.fi`
are symlinks into this folder; a new module needs one.

The stage dump tools (`bin/*dump.fi`) share their front end in `dumpfront.fi`:
a registry the parser needs is set up there, never in one tool only.

Pipeline: `lexer` (text passes: `derive*`, `csalias`, `prelude`, `genspan`) ->
`parser` (and `async*` for `async fn`) -> `mono` -> `sema` -> `lower` -> `fir` ->
`opt*` -> `codegen` -> `outstage` (`as`, `ld`).

Diagnostics have to match firnc0 in code, text and place (gate `tools/neg_compare.sh`). Rules that
sit between the generics pass and the checker: `profcheck` (profiles, `#[interrupt]`, floating point in
the kernel), `inoutcheck` (one `inout` per call). `attrtable` lists the attributes, `hidden_members`
holds the uses of names a module does not export.

Messages that sit apart from the pass raising them: `parserefuse` (unbuilt syntax), `arraylenmsg`,
`monoinfermsg` and `lamreport` (inference), `typemsg` and `fieldmsg` (unknown names, member access),
`unsafecheck` (the `unsafe` sites), `maincheck` (the rule for `main`, last of all checks), `timepath`
(files `comptime` may read), `lowerrefuse`. `attrparse` reads the attributes for the parser.
`report.pend_flush` keeps the order of firnc0 where later passes print for themselves.

Token passes behind the lexer: `macro{tok,decl,splice}` (`macro`), `reflect` (`comptime for` over fields).
`derive_readgen` writes `from_json`. Compile time: `construn` (statements, expressions), `construnplace` (arrays,
structs, assignment), `constfloat`, `cvalue` (values), `cencode` (bytes of a `static`).
Tests: `tests/790*.fi`, `tools/langprobe/compile_time.probe`.

Interfaces: `iface` (registry, checks, `dyn I`), `ifacegen` (contract of generic interface
methods), `genmethod` (solves them per call), `assoc` (associated types), `genimpl` (`impl I for Box[T]`).

Generics: `mono` (instances, literal arguments), `bounddiag` (messages about type arguments), `constparam` (`const N: usize`); `lam*` gathers the evidence
for inferred arguments. Tests: `tests/76[23]*.fi`, `tools/langprobe/generics.probe`.
The borrow check (twin of `compiler/src/borrowcheck/`) is `borrow.fi` (entry) with `borrow_{walk,expr,loops,assign,
calls,scope,closures,handles}` for the walk, `borrow_{state,views,types,cx}` for the owner sets, `borrow_summary` for the function
summaries, `borrow_raw` for containers with raw storage, `borrow_effects` for freeing calls and `borrow_{report,messages}` for the texts.

Patterns and `match`: `patparse.fi` -> `pattern.fi` (the one representation) ->
`patcheck.fi` / `matchcheck.fi` -> `matchcover.fi` (the only exhaustiveness
check) -> `patlower.fi` with `patplan.fi` and `pattests.fi`. `patstmt.fi` turns `if let`,
`while let`, `let .. else`, `let` and `for` heads into a `match`. Twins of
`compiler/src/match_*.rs` and `pattern_stmt.rs`; sequence patterns are in `patseq.fi`,
loop labels in `looplabel.fi`. Gates: `tools/langprobe` area `patterns`, `tests/754*.fi`,
`tests/neg/754*.fi`, `tests/neg/755*.fi`.

Contracts (`requires` / `ensures` / `#[no_panic]`, twin of `compiler/src/contracts/`): `parser.fi`
writes marker statements, `contractdesugar.fi` (with `contractnodes`, `contractpure`, `contracttext`,
`contracttree`) splits the function after `mono` and fills `contracttable`; `sema.fi` and `lower.fi`
handle the check call. The prover runs between them: `contractprove` (entry) -> `contractwalk`
(statements, loops; `contractwrites`) -> `contractexpr` -> `contractoblige` / `contractcall` ->
`contracteffect` / `contractcond` -> `contractterm` -> `contractenv` -> `contractlinear` over `int128`;
`contractctx` holds the walk state. Gate: `tools/contracts/run.sh`.

Vector and crypto intrinsics: `simdtable.fi` is the table (names, operand kinds, x86-64 text), `simd.fi` reads it;
`sema.fi` checks a call, `lower.fi` makes `O_SIMD`, `codegen.fi` loads the operands. `v128` is a
built-in struct (`types.fi::v128_ty`). Tests: `tests/1614_simd_ops.fi`, `tests/7811_simd_sums.fi`,
`tests/neg/simd_*.fi`.

Effects (`needs` / `assumes`, twin of `compiler/src/effects/`): `parser.fi` reads
the clause, `effectclauses` takes it off, `effectrequire` is `--require-needs`,
`effectgraph` / `effectorigin` / `effectsums` / `effectsolve` compute the sets,
`effectreport` writes the messages. Gate: `tools/effects/run.sh`.

Error unions: `err.fi` (registry and layout), `errview.fi` (a set or union as an enum for `match`
and `drop`), `errpat.fi` (`Ok`/`Err`), `errshape.fi` (`{e}`), `errentry.fi` (`main` returning an
error). Twin of `compiler/src/errors/`; gate: `tools/langprobe` area `errors`.

`for` over a value: `forloop` (rewrites the marker once the type is known), `forcount`
(counting loop), `fortree` (tree helpers), `chainscan` (which iteration libraries to
load), `oncall` (methods made per call). Twin of `compiler/src/forloop/`; tests
`tests/75??_*.fi`.

Text and `char`: `chartype.fi`, `holes.fi`, `printany.fi`, `textloop.fi`, `loopscan.fi` (twins of the modules of
the same purpose in `compiler/src`, see its README); gate `tools/langprobe/text.probe`.

Keys and small comfort: `indexsugar.fi` (`a[i]`, `a[i] = v`, `a op= b`, the
`std.map` key intrinsics; called from `sema.fi`), `localfn.fi` and `privacy.fi`
(`fn` in `fn` and `priv`; filled by `parser.fi`). Tests: `tests/764*.fi`,
`tests/neg/765*.fi`.

Gates: `tools/diff_c0c1.sh` (includes `tools/firnc1_debt.sh`, the ratchet of
skipped tests), `tools/fixpoint.sh`, and the `tools/*_compare.sh` scripts that
compare each stage with firnc0.
