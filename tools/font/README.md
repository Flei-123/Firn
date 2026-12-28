# tools/font

Generators for tables in `lib/font`. `gen_emoji_data.py <emoji-data.txt> <out.fi>` writes `lib/font/emoji_data.fi`.

`run.sh` (part of `tools/fui/run.sh`): `cffload.py` checks OpenType/CFF fonts through `font.ttf` against fontTools and
feeds damaged CFF tables to it.
