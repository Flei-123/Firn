# tools/mc/capes

`run_cape_math.sh [off]` compares `lib/mc/client/cape` with vanilla's own classes: `CapeOracle.java` runs
`Player.moveCloak`, `PlayerModel` and `CapeLayer` from the client jar, `cape_probe.fi` runs the client code on the same
`cases.txt`, `compare.py` checks both. The picture on screen is `tools/mc/play/run_capes.sh`.
