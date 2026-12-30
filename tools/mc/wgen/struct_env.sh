# Shared setup of the structure gates (source it from the repository root): compiler, work dir, data, oracle.
ROOT=$(pwd)
FIRNC=${FIRNC:-$(ls -d /root/.firn/versions/*/bin/firnc 2>/dev/null | sort -V | tail -1)}
export FIRNLIB="$ROOT/lib"
JARS=${MC_JARS:-/root/.w5/jars}
JDK25=${JDK25:-/root/tools/jdk25}
MOJ="$JARS/server-1.20.1-mojang.jar"
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT

[ -s "$MOJ" ] || { echo "  SKIP  structures (no $MOJ; surface_oracle.sh creates it)"; exit 0; }

# struct_probe <name>: compiles tools/mc/wgen/<name>.fi to $W/<name>.
struct_probe() {
    "$FIRNC" --opt-level=${WG_OPT:-release-fast} -o "$W/$1" "tools/mc/wgen/$1.fi" 2>"$W/err" \
        || { echo "  FAIL  compile $1"; head -20 "$W/err"; exit 1; }
}

# The generator data plus the structure data of the user's jar, in $W/data.
struct_data() {
    cp -r tools/mcgen/worldgen/1.20.1 "$W/data"
    bash tools/mc/wgen/extract_struct_data.sh "$JARS/server-1.20.1.jar" "$W/data" \
        || { echo "  FAIL  extract structure data"; exit 1; }
}

# struct_oracle <Class>...: compiles the oracle classes; sets CP to run them.
struct_oracle() {
    unzip -qo "$JARS/server-1.20.1.jar" 'META-INF/libraries/*' -d "$W/j"
    CP="$MOJ:$(find "$W/j/META-INF/libraries" -name '*.jar' | tr '\n' ':')"
    local files=()
    for c in "$@"; do files+=("tools/mc/wgen/oracle/$c.java"); done
    "$JDK25/bin/javac" --release 17 -nowarn -cp "$CP" -d "$W/c" "${files[@]}" 2>"$W/err" \
        || { echo "  FAIL  compile oracle"; head -20 "$W/err"; exit 1; }
    CP="$W/c:$CP"
}

# oracle_blocks <dump> <terrain|full>: WgStructureBlockOracle against a dump; needs struct_data and struct_oracle. It runs in the
# work dir, where vanilla may write its logs.
oracle_blocks() {(
    cd "$W"
    "$JDK25/bin/java" -XX:+UnlockDiagnosticVMOptions -XX:-UseLibmIntrinsic \
        -Dwg.ftdir="$W/data/placed_feature" -Dwg.tags="$W/data/tags/blocks" -Dwg.features=dir \
        -cp "$CP" net.minecraft.world.level.levelgen.WgStructureBlockOracle "$1" "$2" 2>"$W/jerr" | grep -v WARN
    exit ${PIPESTATUS[0]}
)}
