# tools/shaping

Gate for the run shaper (`lib/fui/runshape.fi`, `lib/fui/shapethai.fi`, `lib/font/gposmark.fi`): `bash tools/shaping/run.sh`
compares glyph ids and positions with HarfBuzz (test reference only). Known deviations are listed in
`runshape_cross.py`. Callers of the shaper: Certus `lib/font/complextext.fi`.
