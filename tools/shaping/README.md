# tools/shaping

Gate for the run shaper (`lib/fui/runshape.fi`, `lib/fui/shapethai.fi`, `lib/fui/syllabic/`, `lib/font/gposmark.fi`):
`bash tools/shaping/run.sh` compares glyph ids and positions with HarfBuzz (test reference only) and feeds damaged
layout tables to the shaper. Known deviations are listed in `runshape_cross.py` and `syllabic_cases.py`; the words of
the syllabic scripts are in `words.py`. `SHAPING_FONT_DIR=<folder with NotoSans*-Regular.ttf>` adds the Noto cases
(Telugu, Kannada, Khmer and Myanmar have no other test font). Callers of the shaper: Certus `lib/font/complextext.fi`.
