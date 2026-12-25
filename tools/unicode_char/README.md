# unicode_char

Generates `lib/std/chartables.fi` (the data behind the `char` methods of `std.chars`) from the
Unicode data of CPython: `python3 -I tools/unicode_char/gen.py`. Test: `tests/7521_char_methods.fi`.
