# tools/effects

Gate `effects` (tools/gate/checks.list): `needs` / `assumes` behave the same in
both compilers. `bash tools/effects/run.sh`; cases are `tests/neg/*_effects_*.fi`
and `tests/*_effects_*.fi`. Implementation: compiler/src/effects/ and
lib/firnc1/effect*.fi.
