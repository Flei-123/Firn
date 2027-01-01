# Shared setup of the structure gates (source it from the repository root): compiler, work dir, data, oracle.
ROOT=$(pwd)
. "$ROOT/tools/testkit/firnc.sh"
. "$ROOT/tools/mc/wgen/oracle_java.sh"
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

# struct_block_oracle: the classes behind WgStructureBlockOracle, the same set for every block gate.
struct_block_oracle() {
    struct_oracle WgStructureBlockOracle WgCodePieces WgOceanRuins WgTemplateEntities WgSurfaceOracle WgCarve \
        WgFeatures WgVanilla
}

# oracle_blocks <dump> <terrain|full>: WgStructureBlockOracle against a dump; needs struct_data and struct_oracle. It runs in the
# work dir, where vanilla may write its logs.
oracle_blocks() {(
    cd "$W"
    oracle_java -XX:+UnlockDiagnosticVMOptions -XX:-UseLibmIntrinsic \
        -Dwg.ftdir="$W/data/placed_feature" -Dwg.tags="$W/data/tags/blocks" -Dwg.features=dir \
        -cp "$CP" net.minecraft.world.level.levelgen.WgStructureBlockOracle "$1" "$2" "${WG_DIM:-overworld}" 2>"$W/jerr" | grep -v WARN
    exit ${PIPESTATUS[0]}
)}

# run_probe <data> <terrain|full> <out> <seed:cx:cz>...: needs struct_probe village_probe.
run_probe() {
    "$W/village_probe" "${@:1:2}" "${WG_DIM:-overworld}" "${@:4}" >"$3" || { echo "  FAIL  village_probe"; head -5 "$3"; exit 1; }
}

# check_blocks <label> <terrain|full> <seed:cx:cz>...: the dump against the vanilla oracle; sets ERR on a difference.
check_blocks() {
    local label=$1 stage=$2
    shift 2
    run_probe "$W/data" "$stage" "$W/got_$stage.txt" "$@"
    if oracle_blocks "$W/got_$stage.txt" "$stage" >"$W/report_$stage.txt"; then
        grep '^chunks \|]: chunks ' "$W/report_$stage.txt" | sed "s/.*chunks /  ok    $label: chunks /"
    else
        echo "  FAIL  $label"; grep -E "Exception|Caused|KIND |chunks " "$W/report_$stage.txt" | head -20 | cut -c1-200; ERR=1
    fi
    [ -z "${KEEP:-}" ] || cp "$W/got_$stage.txt" "$W/report_$stage.txt" "$KEEP"/
}

# expect_red <data_dir> <seed:cx:cz>...: negative control. Red only counts with reported differences: a crashing
# oracle is not a detected change.
expect_red() {
    local data=$1
    shift
    run_probe "$data" full "$W/bad.txt" "$@"
    if ! oracle_blocks "$W/bad.txt" full >"$W/bad_report.txt" && grep -q 'WRONG ' "$W/bad_report.txt"; then
        echo "  ok    negative control goes red ($(grep -c 'WRONG ' "$W/bad_report.txt") reported differences)"
    else
        echo "  FAIL  negative control shows no difference"; ERR=1
    fi
}

# gate_structures <label> <chunk list> <structure_set>...: full block comparison, then the negative control with the
# placement grids of those sets moved, which puts the structures elsewhere.
gate_structures() {
    local label=$1 chunks=$2
    shift 2
    check_blocks "$label blocks identical" full $chunks
    [ $ERR = 0 ] && echo "  ok    structures covered: $(grep -o ']: start [-0-9]* [a-z_]*' "$W/report_full.txt" \
        | awk '{print $NF}' | sort | uniq -c | tr -s ' \n' ' ')"
    cp -r "$W/data" "$W/bad"
    # Ring placements ignore the salt, so their gate moves another number (NUDGE=distance).
    for f in "$@"; do sed -i -E "s/(\"${NUDGE:-salt}\": *)([0-9]+)/\11\2/" "$W/bad/structure_set/$f.json"; done
    expect_red "$W/bad" $chunks
}
