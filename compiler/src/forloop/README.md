# forloop: `for` over a value

One mechanism for every `for x in value` (design `language-wave-25.md` section 1).
The parser cannot know what the value is, so it leaves a *marker loop*; once the
type of the source is known the marker becomes a concrete loop.

| File | Job |
|---|---|
| `head.rs` | parser side: builds the marker from `for name in e` / `for (a, b) in e` |
| `source.rs` | decides from the type how the source is walked |
| `resolve.rs` | rewrites one marker; called by `lambda.rs` (and `asyncfn/cfg.rs`) |
| `counted.rs` | counting loop for arrays, `Vec`, `str`, `enumerate(..)`, `zip(..)` |
| `drain.rs` | `next` loop for iterators and values with `iter` / `pairs` |

Sequence intrinsics (`__each_len`, element access) stay in `../foreach.rs`.
Twin in firnc1: `lib/firnc1/forloop.fi`. Tests: `tests/75??_*.fi`, the gate in `mod.rs`, `tools/langprobe/iteration.probe`.
