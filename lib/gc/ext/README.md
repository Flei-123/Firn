# lib/gc/ext — GC runtime overlays

Overlays on top of `lib/gc/gc.fi`, loaded only for the `certus` GC profile
(`FIRNC_GC_RUNTIME=certus` or `--gc-cards`). The list and order are in
`compiler/src/gc_ext/mod.rs` (`CERTUS`). State offsets must stay unique
(checked by the `gc_ext` unit tests).

- `certus.fi` — Certus collector: chunk arena, incremental/parallel cycle, pauses.
- `cards.fi` — card table plus the barrier verifier (`gc_cards_enable`, `--gcverify=1` in Certus).
- `genstats.fi` — generational statistics per verifier cycle (`gc_gen_diag`): dirty cards, dirty old blocks, young survivors.
- `chunkcache.fi` — released chunks of large objects stay mapped and are handed out again (`gc_large_reuse_count`).
- `par.fi` — parallel mark helpers (program stopped, one burst per slice).
- `conc.fi` — the same helpers mark while the program runs (`gc_conc_set`); lists the rules that keep it sound.
- `sweep.fi` — helpers sweep whole chunks while the program runs, the program thread only takes finished chunks over.

Moving pointers inside a buffer without a barrier per store needs `__gc_move_span` afterwards.

The thread-state protocol (publish state, park, resume, stop the world) exists once, in
`gc.fi`: overlays must not redefine it (gate `certus_overlay_does_not_fork_the_stop_protocol`).

Tests: `bash tools/gc_certus/run.sh` (tests/gc_certus/*.fi, part of `test.sh`),
`cargo test --release gc_ext` in `compiler/`.
