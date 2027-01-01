#!/bin/bash
# Build the UIA COM checks (uiacom_main.fi, uiascroll_main.fi) for Windows and run them under Wine (the COM glue,
# through its own vtables). FIRNC defaults to the main compiler; the temp dir is removed on exit.
set -u
R=$(cd "$(dirname "$0")/../.." && pwd)
. "$R/tools/testkit/firnc.sh"
D=$(mktemp -d)
trap 'rm -rf "$D"' EXIT
# run.sh section 19 looks for each source path literally
for src in tools/fui/uiacom_main.fi tools/fui/uiascroll_main.fi; do
    FIRNLIB=$R/lib $FIRNC --opt-level=dev --target=x86_64-windows -o "$D/$(basename "$src" _main.fi).exe" "$R/$src" || exit 2
done
export WINEPREFIX=$D/wp WINEDEBUG=-all WINEDLLOVERRIDES="mscoree,mshtml=d"
. "$R/tools/fui/wineboot.sh"
wine_boot || exit 2
rc=0
for t in uiacom uiascroll; do
    tag=$(echo "$t" | tr a-z A-Z)
    timeout 120 /usr/lib/wine/wine64 "$D/$t.exe" 2>&1 | tee "$D/$t.txt"
    grep -q "$tag bad=0" "$D/$t.txt" || rc=1
done
exit $rc
