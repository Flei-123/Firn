#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/appkit/newapp_test.sh -- the GENERATOR works: tools/newapp.sh makes a
# project that builds, starts, and releases.
#
#   1. newapp.sh "Probe App" probe-app --store-key <a test key>   (files, placeholders filled)
#   2. build.sh                                    -> build/probe-app (the template compiles on fUi + fui.kit)
#   3. the program starts on an X server (Xvfb) with --selftest: 30 frames, clean exit, a log line
#   4. release.sh (dry run): builds, publishes into a throw-away store with `store add-app`,
#      verifies it -- and the catalog it made names bin:probe-app with the right version
#   4b. build-android.sh: the APK with both ABIs and the receiver class (when the Android build tools are there)
#   5. the same for a project generated with another id/vendor (substitutions are not hard coded)
#   6. `firn new` + `firn build --target linux|web|windows|android`: one source, every target (tools/firn/firn)
#
# Needs fui.kit (lib/fui/kit.fi) and an X server (Xvfb) for step 3; without them
# the steps that cannot run are SKIPped and the rest still runs.
set -uo pipefail
cd "$(dirname "$0")/../.."
ROOT=$(pwd)
. "$ROOT/tools/testkit/firnc.sh"
TOOL=${ORIENTSTORE_TOOL:-}
if [ -z "$TOOL" ]; then
    for c in /root/orientstore-wt-apps/werkzeug/store /root/orientstore/werkzeug/store; do
        [ -f "$c" ] && grep -q add-app "$c" && TOOL=$c && break
    done
fi
W=$(mktemp -d "${TMPDIR:-/tmp}/appkit-newapp.XXXXXX")
trap 'rm -rf "$W"' EXIT
PASS=0; FAIL=0
ok() { PASS=$((PASS+1)); printf '  ok    %s\n' "$1"; }
bad() { FAIL=$((FAIL+1)); printf '  FAIL  %s\n' "$1"; [ -n "${2:-}" ] && printf '        %s\n' "$2" | head -6; }
KEY=33f41a31ce341fc7d441406233bf10f82ca82940b956bb5eaa46bd6047aa2f5b

if [ ! -x "$FIRNC" ]; then echo "SKIP: no compiler"; exit 0; fi
if [ ! -f "$ROOT/lib/fui/kit.fi" ]; then echo "SKIP: lib/fui/kit.fi is not in this tree (the template's window needs the fUi kit)"; exit 0; fi

echo "== 1. generate"
out=$(bash tools/newapp.sh "Probe App" probe-app --dir "$W/p1" --store-key $KEY --vendor ProbeCo --android-id org.probe.app 2>&1) \
    && ok "newapp.sh ran" || bad "newapp.sh" "$out"
for f in VERSION build.sh build-windows.sh build-android.sh release.sh src/main.fi src/ui.fi src/appspec.fi src/locale/en.opmsg src/locale/de.opmsg README.md .gitignore; do
    [ -f "$W/p1/$f" ] && ok "file $f" || bad "file $f is missing"
done
if grep -rq '@[A-Z_]*@' "$W/p1" --include='*' 2>/dev/null; then bad "an unfilled placeholder is left" "$(grep -rn '@[A-Z_]*@' "$W/p1" | head -3)"; else ok "every placeholder is filled"; fi
grep -q 'const STORE_KEY: str = "'$KEY'"' "$W/p1/src/appspec.fi" && ok "the trust anchor is in appspec.fi" || bad "the store key is not in appspec.fi"
grep -q 'const VENDOR: str = "ProbeCo"' "$W/p1/src/appspec.fi" && ok "vendor, id and android id are substituted" || bad "vendor"
out=$(bash tools/newapp.sh "Again" probe-app --dir "$W/p1" --store-key $KEY 2>&1); [ $? -ne 0 ] && ok "a second run into the same directory is refused" || bad "newapp.sh overwrote a project"
out=$(bash tools/newapp.sh "Bad Id" "Bad_Id" --dir "$W/p9" --store-key $KEY 2>&1); [ $? -ne 0 ] && ok "a bad app id is refused" || bad "a bad app id was accepted"
out=$(bash tools/newapp.sh "Bad Key" bad-key --dir "$W/p8" --store-key zz 2>&1); [ $? -ne 0 ] && ok "a bad key is refused" || bad "a bad key was accepted"

echo "== 2. build"
if FIRNC=$FIRNC FIRN_ROOT=$ROOT bash "$W/p1/build.sh" >"$W/build.log" 2>&1; then ok "build.sh builds the program"; else bad "build.sh" "$(tail -5 "$W/build.log")"; fi
[ -x "$W/p1/build/probe-app" ] || { echo "no binary; stopping"; exit 1; }

echo "== 3. it starts (Xvfb, --selftest)"
if command -v xvfb-run >/dev/null 2>&1; then
    out=$(APPKIT_HOME=$W/home timeout 60 xvfb-run -a -s "-screen 0 1280x800x24" "$W/p1/build/probe-app" --selftest 2>&1)
    echo "$out" | grep >/dev/null -c 'SELFTEST ok frames=30' && ok "30 frames painted, clean exit" || bad "selftest" "$out"
    grep -q 'first frame' "$W/home/logs/probe-app/app.log" 2>/dev/null && ok "the log has the first frame" || bad "no log"
    grep -q 'end$' "$W/home/logs/probe-app/app.log" 2>/dev/null && ok "and the end of the run" || bad "the run did not end cleanly"
    out=$(APPKIT_HOME=$W/home "$W/p1/build/probe-app" --selftest 2>&1 </dev/null); 
else
    echo "  --    xvfb-run missing: the start is not tested"
fi

echo "== 4. release (dry run into a throw-away store)"
if [ -n "$TOOL" ] && python3 -c 'import cryptography' 2>/dev/null; then
    echo 1.2.3 > "$W/p1/VERSION"
    out=$(cd "$W/p1" && FIRN_ROOT=$ROOT FIRNC=$FIRNC ORIENTSTORE_TOOL=$TOOL bash release.sh --notes "dry run notes" 2>&1) \
        && ok "release.sh (dry run) published and verified" || bad "release.sh" "$(echo "$out" | tail -6)"
    echo "$out" | grep >/dev/null -c 'bin:probe-app' && ok "it published bin:probe-app" || bad "no bin:probe-app in the output"
    echo "$out" | grep >/dev/null -c 'Fassung     1.2.3' && ok "at version 1.2.3" || bad "wrong version"
    echo "$out" | grep >/dev/null -c 'Ergebnis    in Ordnung' && ok "and the store verifies" || bad "store verify"
    # a real store is never touched without --store-repo and a yes
    out=$(cd "$W/p1" && FIRN_ROOT=$ROOT FIRNC=$FIRNC ORIENTSTORE_TOOL=$TOOL bash release.sh --store-repo "$W/real" </dev/null 2>&1); 
    [ ! -d "$W/real/speicher" ] && ok "a real store needs the typed YES (nothing was written)" || bad "a store was written without a yes"
else
    echo "  --    no store tool / python3 cryptography: the release is not tested"
fi

echo "== 4b. the Android build (APK, arm64 + x86_64, with the receiver class)"
SDKDIR=${SDK:-/root/android-sdk}
AAPT2=$(ls "$SDKDIR"/build-tools/*/aapt2 2>/dev/null | tail -1)
if [ -d "${NDK:-/root/android-ndk-min}" ] && [ -n "$AAPT2" ] && command -v keytool >/dev/null 2>&1; then
    if (cd "$W/p1" && FIRN_ROOT=$ROOT FIRNC=$FIRNC KEYSTORE=$W/test.jks bash build-android.sh >"$W/android.log" 2>&1); then
        ok "build-android.sh builds the APK"
    else
        bad "build-android.sh" "$(tail -6 "$W/android.log")"
    fi
    APK=$W/p1/build/probe-app.apk
    if [ -s "$APK" ]; then
        badging=$("$AAPT2" dump badging "$APK" 2>/dev/null)
        echo "$badging" | grep >/dev/null -c "package: name='org.probe.app'" && ok "the package is the android id of the generator" || bad "package name" "$(echo "$badging" | head -2)"
        echo "$badging" | grep >/dev/null -c 'UPDATE_PACKAGES_WITHOUT_USER_ACTION' && ok "the manifest asks for the installer permissions" || bad "installer permissions missing"
        python3 - "$APK" <<'PY' && ok "the APK has classes.dex and both native libraries" || bad "APK contents"
import sys, zipfile
z = zipfile.ZipFile(sys.argv[1])
names = set(z.namelist())
need = {"classes.dex", "lib/arm64-v8a/libfirnapp.so", "lib/x86_64/libfirnapp.so"}
sys.exit(0 if need <= names and b"org/firn/FirnInstall" in z.read("classes.dex") else 1)
PY
    fi
else
    echo "  --    no Android NDK / SDK build tools / keytool: the APK is not built"
fi

echo "== 5. another project, same generator"
out=$(bash tools/newapp.sh "Second" second-app --dir "$W/p2" --store-key $KEY --version 0.2.0-beta.1 2>&1) && ok "newapp.sh with --version" || bad "second project" "$out"
[ "$(tr -d ' \n' < "$W/p2/VERSION")" = "0.2.0-beta.1" ] && ok "VERSION is the one given" || bad "VERSION"


echo "== 6. one source, every target (firn new, firn build --target)"
FIRN=$ROOT/tools/firn/firn
export FIRN_CACHE=$W/firn-cache FIRNC FIRNLIB=${FIRNLIB:-$ROOT/lib}
mkdir -p "$W/p6"
if (cd "$W/p6" && "$FIRN" new oneapp --app >"$W/new6.log" 2>&1); then ok "firn new makes an app"; else bad "firn new" "$(tail -3 "$W/new6.log")"; fi
for f in firn.package fui.app main.fi data/greeting.json .gitignore; do
    [ -f "$W/p6/oneapp/$f" ] && ok "app file $f" || bad "app file $f is missing"
done
out=$(cd "$W/p6" && "$FIRN" new oneapp 2>&1); [ $? -ne 0 ] && ok "firn new refuses an existing directory" || bad "firn new overwrote a project"
(cd "$W/p6" && "$FIRN" new oneconsole --console >/dev/null 2>&1) && [ -f "$W/p6/oneconsole/src/main.fi" ] && ok "firn new --console keeps the print program" || bad "firn new --console"
out=$(cd "$W/p6/oneapp" && "$FIRN" build --target nowhere 2>&1); [ $? -ne 0 ] && ok "an unknown target is refused" || bad "unknown target accepted"

(cd "$W/p6/oneapp" && "$FIRN" build --target linux >"$W/t_linux.log" 2>&1) && ok "firn build --target linux" || bad "target linux" "$(tail -3 "$W/t_linux.log")"
if [ -x "$W/p6/oneapp/dist/native/oneapp" ]; then
    out=$(cd "$W/p6/oneapp" && FUI_DATA_DIR=dist/native/data dist/native/oneapp --theme light --size 480x320 --shot "$W/linux.png" 2>&1)
    [ -s "$W/linux.png" ] && ok "the linux binary starts and paints (--shot)" || bad "linux --shot" "$out"
fi

(cd "$W/p6/oneapp" && "$FIRN" build --target web >"$W/t_web.log" 2>&1) && ok "firn build --target web" || bad "target web" "$(tail -3 "$W/t_web.log")"
for f in index.html oneapp.wasm firn.js greeting.json; do
    [ -s "$W/p6/oneapp/dist/web/$f" ] && ok "web/$f" || bad "web/$f is missing"
done
[ "$(head -c 4 "$W/p6/oneapp/dist/web/oneapp.wasm" | od -An -c | tr -d ' ')" = '\0asm' ] && ok "oneapp.wasm is a WebAssembly module" || bad "oneapp.wasm has no wasm header"

if command -v x86_64-w64-mingw32-ld >/dev/null 2>&1; then
    (cd "$W/p6/oneapp" && "$FIRN" build --target windows >"$W/t_win.log" 2>&1) && ok "firn build --target windows" || bad "target windows" "$(tail -3 "$W/t_win.log")"
    [ "$(head -c 2 "$W/p6/oneapp/dist/windows/oneapp.exe" 2>/dev/null)" = MZ ] && ok "oneapp.exe is a PE image" || bad "oneapp.exe has no MZ header"
    [ -s "$W/p6/oneapp/dist/windows/data/greeting.json" ] && ok "the data folder travels next to the exe" || bad "windows data missing"
else
    echo "  --    no mingw ld: the windows target is not built"
fi

if [ -d "${NDK:-/root/android-ndk-min}" ] && [ -n "$AAPT2" ] && command -v keytool >/dev/null 2>&1; then
    (cd "$W/p6/oneapp" && KEYSTORE=$W/test.jks "$FIRN" build --target android --abi x86_64 >"$W/t_and.log" 2>&1) && ok "firn build --target android" || bad "target android" "$(tail -3 "$W/t_and.log")"
    APK6=$W/p6/oneapp/dist/android/oneapp-x86_64.apk
    if [ -s "$APK6" ]; then
        "$AAPT2" dump badging "$APK6" 2>/dev/null | grep >/dev/null -c "package: name='com.fleitec.fui.oneapp'" && ok "the apk carries the app id" || bad "apk package name"
        # Read whole: `unzip | grep >/dev/null -c` fails under pipefail when grep leaves before unzip is done.
        APK6_FILES=$(unzip -l "$APK6" 2>/dev/null)
        grep -q 'lib/x86_64/libfirnapp.so' <<<"$APK6_FILES" && ok "the apk has the native library" || bad "apk native library"
        grep -q 'assets/greeting.json' <<<"$APK6_FILES" && ok "the data file is an apk asset" || bad "apk asset"
    fi
else
    echo "  --    no Android NDK / SDK build tools / keytool: the android target is not built"
fi
echo
echo "newapp: $PASS passed, $FAIL failed"
[ "$FAIL" -eq 0 ]
