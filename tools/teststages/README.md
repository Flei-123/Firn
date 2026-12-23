# test.sh stages

`bash test.sh --stage N` runs one stage; `tools/teststages/run.sh [--heavy|--parallel|--list]` runs all.
`stages.txt` maps section ids to stages (34 stages). The long sections are spread over several stages: 16 and 17
(self_compare and fixpoint corpus), 43 (aarch64 cases), 38b and 38c (tools/mc/run.sh libraries and play runs).
An id may carry a shard: `3@2/8` runs shard 2 of 8 of section 3
(programs are dealt round robin via TEST_SHARD_INDEX / TEST_SHARD_COUNT). One stage holds at most one shard of an id.
Ids missing from stages.txt run in the last stage.

Measured 25.10.2026 through heavy at load 15-45 (wall seconds, inflated by load), previous 10-stage layout
with section 3 in 4 shards: stage 1: 1961, 2: 2695 (shard 2/4 about 2360), 4: 2691, 5: 1847 (section 34: 1436),
6: 3801 (section 16 self_compare: 2619), 8: >3500 (section 43 aarch64: 2126, section 24: 732).
Section 3 therefore runs in 8 shards, sections 16/17, 34 and 43 are alone or paired with one shard.
Longest remaining pieces: section 16 (stage 10) and section 43 (stage 11).

Known red on main (not regressions): sema_compare, fir_compare (tests/diff/layout_00.fi), ffi win_wgl_probe under Wine,
aarch64 run.sh, tools/checked/run.sh (sub_i8 message), fixpoint, js run, english, fmt.

Measured 25.10.2026 (12-stage layout, load 25-38, heavy queue waits included): stage 9: 1313 s (red: parser_compare, fixed; fmt/english are stage 12).
Stages 6, 8, 10, 11, 12 ran 55+ min wall at this load (stage 8 section 3 shard 8: about 1180 s before section 34; stage 11 aarch64 974 of 999 identical).
Stage 12 red: english (r59) and fmt (r48), both old.

04.11.2026 stable gate (2 cores, nice 19): stages 5 and 6 hit the 180 min heavy cap. Measured 29.10. (stage5rest): section 69 2755 s, 81 932 s, 82 858 s, 83 636 s, 80 572 s. Stage 5 is now 5 + 13 + 14, stage 6 is 6 + 15.

11.11.2026 stable gate: stage 10 (sections 16 + 17) hit the 180 min heavy cap at load 30+. Section 17 (fixpoint.sh without
FIXPOINT_STAGES_ONLY) runs the whole corpus through self_compare a second time with .firnc2, so stage 10 held two full corpus
passes (section 16 alone: 3830 s). Sections 16 and 17 now run in 3 shards (SELF_COMPARE_SHARD from TEST_SHARD_INDEX/COUNT):
stages 10, 19, 20. self_compare prints ELAPSED, fixpoint prints CORPUS TIME.

23.12.2026: stages that took 72-146 min (16/17, 43, 38b, 38c, 69) were split so that each should stay below 60 min.
The split is computed from the section times of the 13.11. run and not yet confirmed by a full run;
`reports/full-suite-<date>.md` shows the real times. `--parallel` runs at most STAGE_PARALLEL (3) stages at once.
