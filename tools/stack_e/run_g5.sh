#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/stack_e/run_g5.sh -- G5: `firnc --shared` for the Windows DLL (x86_64-windows, run under Wine) and the aarch64 .so (run under qemu-aarch64).
# Called by run.sh (gate 134); also usable alone. Wine stages share ~/.wine-firn: never run two at once.
# NOT covered: a real Windows, a real aarch64 machine, alignment-16 structs.
set -uo pipefail
cd "$(dirname "$0")/../.."
. tools/testkit/firnc.sh
D=$(mktemp -d); trap 'rm -rf "$D"' EXIT
export FIRNLIB="$(pwd)/lib"
rc=0
export WINEPREFIX=${WINEPREFIX:-${HOME:-$(getent passwd "$(id -u)" | cut -d: -f6)}/.wine-firn}
# G5: Windows DLL (x86_64-windows, Wine) and aarch64 .so (qemu-aarch64): integer, pointer, f32/f64 exports, more arguments than registers.
# The Wine tiers share ~/.wine-firn: never run two Wine stages at once.
# wine_run <seconds> <exe> <args...>: output and exit status of the program, run in $D. Nothing is added to the output,
# the callers judge its last line. On a loaded machine Wine sometimes gives up before the
# program starts and exits 1 without a word (seen twice, never in 240 runs in a row); every host program here prints a verdict,
# so only silence is run again and a real failure is not.
wine_run() {
    local limit=$1 out rc_wine try
    shift
    for try in 1 2 3; do
        out=$(cd "$D" && WINEDEBUG=-all timeout "$limit" wine "$@" 2>&1); rc_wine=$?
        [ -n "$out" ] || [ "$rc_wine" = 124 ] && break
    done
    printf '%s\n' "$out"
    [ "$rc_wine" = 0 ] || echo "wine exit $rc_wine: $*" >&2
    return "$rc_wine"
}
# The Windows DLL comes from the compiler alone: an empty PATH goes red if `as` or `ld` come back.
PATH=/nonexistent "$FIRNC" --shared --target=x86_64-windows -o "$D/nobin.dll" tools/stack_e/lib_win.fi && echo "ok  Windows DLL without binutils" || { echo "FAIL Windows DLL needs an external tool"; rc=1; }
if command -v wine >/dev/null && command -v x86_64-w64-mingw32-gcc >/dev/null; then
    x86_64-w64-mingw32-gcc -O1 -o "$D/host_win.exe" tools/stack_e/host_win.c || { echo "FAIL mingw host_win"; rc=1; }
    for lvl in dev-fast release-fast; do
        "$FIRNC" --shared --target=x86_64-windows --opt-level=$lvl -o "$D/wd.dll" tools/stack_e/lib_win.fi || { echo "FAIL dll $lvl"; rc=1; continue; }
        [ -e "$D/wd.def" ] || [ -e "$D/wd.o" ] && { echo "FAIL dll $lvl: temp files left"; rc=1; }
        x86_64-w64-mingw32-objdump -p "$D/wd.dll" | grep >/dev/null -c 'wd_gc_chains' || { echo "FAIL dll $lvl: export missing"; rc=1; }
        (wine_run 120 host_win.exe wd.dll win | grep >/dev/null -c 'all ok') && echo "ok  Windows DLL under Wine ($lvl)" || { echo "FAIL DLL host (wine, $lvl)"; rc=1; }
    done
    "$FIRNC" --shared --target=x86_64-windows -o "$D/rt.dll" tools/stack_e/lib_rt.fi || { echo "FAIL dll lib_rt"; rc=1; }
    (wine_run 120 host_win.exe rt.dll rt | grep >/dev/null -c 'all ok') && echo "ok  runtime (heap, jobs, GC on 4 threads) in a Windows DLL" || { echo "FAIL DLL runtime (wine)"; rc=1; }
    # floats and stack arguments: Win64 thunk (rcx/rdx/r8/r9 | xmm0-3 | stack  ->  System V placement), same C host as the .so tiers
    x86_64-w64-mingw32-gcc -O1 -o "$D/host_abi.exe" tools/stack_e/host_abi.c || { echo "FAIL mingw host_abi"; rc=1; }
    for lvl in dev-fast release-fast; do
        "$FIRNC" --shared --target=x86_64-windows --opt-level=$lvl -o "$D/abi.dll" tools/stack_e/lib_abi.fi || { echo "FAIL dll lib_abi $lvl"; rc=1; continue; }
        (wine_run 120 host_abi.exe abi.dll | grep >/dev/null -c 'host_abi: all ok') && echo "ok  Windows DLL floats + stack arguments under Wine ($lvl)" || { echo "FAIL DLL float/stack ABI (wine, $lvl)"; rc=1; }
    done
    # structs by value in DLL exports (r506): sizes 1-8 in the slot, odd sizes via a pointer, 12/16 as two words, 24 as a pointer,
    # float words, struct results in rax / through the hidden pointer; the same C host would pass them to a mingw-built library
    x86_64-w64-mingw32-gcc -O1 -o "$D/host_struct.exe" tools/stack_e/host_struct.c || { echo "FAIL mingw host_struct"; rc=1; }
    for lvl in dev-fast release-fast; do
        "$FIRNC" --shared --target=x86_64-windows --opt-level=$lvl -o "$D/st.dll" tools/stack_e/lib_struct.fi || { echo "FAIL dll lib_struct $lvl"; rc=1; continue; }
        (wine_run 120 host_struct.exe st.dll | grep >/dev/null -c 'host_struct: all ok') && echo "ok  Windows DLL structs by value under Wine ($lvl)" || { echo "FAIL DLL struct ABI (wine, $lvl)"; rc=1; }
    done
    # host threads of their own in a DLL (r506): 4 CreateThread threads attach/detach in two waves (entries recycled), jobs + GC
    x86_64-w64-mingw32-gcc -O1 -o "$D/hat.exe" tools/stack_e/host_attach_win.c || { echo "FAIL mingw host_attach_win"; rc=1; }
    for lvl in dev-fast release-fast; do
        "$FIRNC" --shared --target=x86_64-windows --opt-level=$lvl -o "$D/rta.dll" tools/stack_e/lib_rt.fi || { echo "FAIL dll lib_rt (attach) $lvl"; rc=1; continue; }
        ok=1
        for rep in 1 2 3; do
            (wine_run 300 hat.exe rta.dll | tail -1 | grep >/dev/null -c 'ok  host_attach') || { echo "FAIL DLL attached host threads (wine, $lvl, run $rep)"; rc=1; ok=0; break; }
        done
        [ $ok = 1 ] && echo "ok  Windows DLL attached host threads under Wine ($lvl)"
    done
    # host threads that never call se_attach (r506): the export guard registers them (TLS slot), threads end with and without detach
    x86_64-w64-mingw32-gcc -O1 -o "$D/hna.exe" tools/stack_e/host_noattach_win.c || { echo "FAIL mingw host_noattach_win"; rc=1; }
    for lvl in dev-fast release-fast; do
        "$FIRNC" --shared --target=x86_64-windows --opt-level=$lvl -o "$D/rtn.dll" tools/stack_e/lib_rt.fi || { echo "FAIL dll lib_rt (noattach) $lvl"; rc=1; continue; }
        wine_run 300 hna.exe rtn.dll > "$D/hna.out"
        grep -q 'ok  host_noattach' "$D/hna.out" && echo "ok  Windows DLL unattached host threads under Wine ($lvl)" || { echo "FAIL DLL unattached host threads (wine, $lvl)"; tail -n 5 "$D/hna.out" | sed 's/^/      /'; rc=1; }
    done
    # r576: stale host-thread stacks that the host re-mapped (no-access / guard / read-write) must not be scanned (VirtualQuery over every region)
    x86_64-w64-mingw32-gcc -O1 -o "$D/hrm.exe" tools/stack_e/host_remap_win.c || { echo "FAIL mingw host_remap_win"; rc=1; }
    "$FIRNC" --shared --target=x86_64-windows -o "$D/rtr.dll" tools/stack_e/lib_rt.fi || { echo "FAIL dll lib_rt (remap)"; rc=1; }
    (wine_run 300 hrm.exe rtr.dll | tail -1 | grep >/dev/null -c 'ok  host_remap') && echo "ok  Windows DLL: stale host stacks re-mapped by the host are not scanned" || { echo "FAIL DLL re-mapped stale stack (wine)"; rc=1; }
    # --def: module definition of the exports; dlltool turns it into an import library that links against the DLL
    "$FIRNC" --shared --target=x86_64-windows --def="$D/wdx.def" -o "$D/wd.dll" tools/stack_e/lib_win.fi || { echo "FAIL dll --def"; rc=1; }
    grep -q "^EXPORTS" "$D/wdx.def" && grep -q wd_gc_chains "$D/wdx.def" || { echo "FAIL --def: EXPORTS/wd_gc_chains missing"; rc=1; }
    x86_64-w64-mingw32-dlltool -d "$D/wdx.def" -l "$D/libwd.a" -D wd.dll 2>"$D/err" && [ -s "$D/libwd.a" ] && echo "ok  --def + dlltool import library" || { echo "FAIL dlltool on --def"; rc=1; }
    # a v128 parameter that finds no xmm0-7 register is refused with a clear error (the others are passed: abi_v128_* above)
    # r570: ten v128 parameters (Win64 hands them over as pointers; the thunk puts the ones beyond xmm7 on the stack, 16 aligned)
    x86_64-w64-mingw32-gcc -O1 -o "$D/hv.exe" tools/stack_e/host_v128stack.c || { echo "FAIL mingw host_v128stack"; rc=1; }
    "$FIRNC" --shared --target=x86_64-windows --opt-level=dev-fast -o "$D/v128s.dll" tools/stack_e/lib_v128stack.fi || { echo "FAIL dll lib_v128stack"; rc=1; }
    (wine_run 300 hv.exe v128s.dll | tail -1 | grep >/dev/null -c 'ok  host_v128stack') && echo "ok  Windows DLL ten v128 parameters under Wine" || { echo "FAIL DLL v128 stack parameters (wine)"; rc=1; }
else echo "skip  Windows DLL (no wine / mingw)"; fi
if command -v qemu-aarch64 >/dev/null && command -v aarch64-linux-gnu-gcc >/dev/null && [ -d /usr/aarch64-linux-gnu/lib ]; then
    aarch64-linux-gnu-gcc -O1 -fstack-protector-all -o "$D/host_a64" tools/stack_e/host_a64.c -ldl || { echo "FAIL aarch64 gcc host"; rc=1; }
    aarch64-linux-gnu-gcc -O1 -o "$D/host_abi_a" tools/stack_e/host_abi.c -ldl || { echo "FAIL aarch64 gcc host_abi"; rc=1; }
    aarch64-linux-gnu-gcc -O1 -fstack-protector-all -pthread -o "$D/hostrt_a" tools/stack_e/host_rt.c -ldl || { echo "FAIL aarch64 gcc host_rt"; rc=1; }
    aarch64-linux-gnu-gcc -O1 -fstack-protector-all -pthread -o "$D/hostatt_a" tools/stack_e/host_attach.c -ldl || { echo "FAIL aarch64 gcc host_attach"; rc=1; }
    aarch64-linux-gnu-gcc -O1 -fstack-protector-all -pthread -o "$D/hostnoatt_a" tools/stack_e/host_noattach.c -ldl || { echo "FAIL aarch64 gcc host_noattach"; rc=1; }
    aarch64-linux-gnu-gcc -O1 -o "$D/hostv128_a" tools/stack_e/host_v128stack.c -ldl || { echo "FAIL aarch64 gcc host_v128stack"; rc=1; }
    for lvl in dev-fast release-fast; do
        "$FIRNC" --shared --target=aarch64-linux --opt-level=$lvl -o "$D/abi_a.so" tools/stack_e/lib_abi.fi || { echo "FAIL aarch64 lib_abi $lvl"; rc=1; }
        (cd "$D" && timeout 120 qemu-aarch64 -L /usr/aarch64-linux-gnu ./host_abi_a ./abi_a.so 2>&1 | grep >/dev/null -c 'host_abi: all ok') && echo "ok  aarch64 .so floats + stack arguments under qemu ($lvl)" || { echo "FAIL aarch64 float/stack ABI ($lvl)"; rc=1; }
        # Firn threads (thread_start, jobs workers, GC on 4 threads) and attached host threads in an aarch64 .so
        "$FIRNC" --shared --target=aarch64-linux --opt-level=$lvl -o "$D/rt_a.so" tools/stack_e/lib_rt.fi || { echo "FAIL aarch64 lib_rt $lvl"; rc=1; continue; }
        (cd "$D" && timeout 600 qemu-aarch64 -L /usr/aarch64-linux-gnu ./hostrt_a ./rt_a.so 2>&1 | tail -1 | grep >/dev/null -c 'ok') && echo "ok  aarch64 .so Firn threads + GC + jobs under qemu ($lvl)" || { echo "FAIL aarch64 .so threads (host_rt, $lvl)"; rc=1; }
        (cd "$D" && timeout 600 qemu-aarch64 -L /usr/aarch64-linux-gnu ./hostatt_a ./rt_a.so 2>&1 | tail -1 | grep >/dev/null -c 'ok') && echo "ok  aarch64 .so attached host threads under qemu ($lvl)" || { echo "FAIL aarch64 .so host_attach ($lvl)"; rc=1; }
        # r571: host threads that never call se_attach: the export guard finds them (thread block by stack range + thread id)
        (cd "$D" && timeout 600 qemu-aarch64 -L /usr/aarch64-linux-gnu ./hostnoatt_a ./rt_a.so 2>&1 | tail -1 | grep >/dev/null -c 'ok  host_noattach') && echo "ok  aarch64 .so unattached host threads under qemu ($lvl)" || { echo "FAIL aarch64 .so host_noattach ($lvl)"; rc=1; }
        # r570: ten v128 parameters, two of them on the stack (16 octets, 16 aligned)
        "$FIRNC" --shared --target=aarch64-linux --opt-level=$lvl -o "$D/v128_a.so" tools/stack_e/lib_v128stack.fi || { echo "FAIL aarch64 lib_v128stack $lvl"; rc=1; }
        (cd "$D" && timeout 120 qemu-aarch64 -L /usr/aarch64-linux-gnu ./hostv128_a ./v128_a.so 2>&1 | tail -1 | grep >/dev/null -c 'ok  host_v128stack') && echo "ok  aarch64 .so ten v128 parameters under qemu ($lvl)" || { echo "FAIL aarch64 v128 stack parameters ($lvl)"; rc=1; }
        "$FIRNC" --shared --target=aarch64-linux --opt-level=$lvl -o "$D/a64.so" tools/stack_e/lib_win.fi || { echo "FAIL aarch64 --shared $lvl"; rc=1; continue; }
        readelf -d "$D/a64.so" | grep >/dev/null -c TEXTREL && { echo "FAIL aarch64 $lvl: TEXTREL"; rc=1; }
        (cd "$D" && timeout 300 qemu-aarch64 -L /usr/aarch64-linux-gnu ./host_a64 ./a64.so 2>&1 | grep >/dev/null -c 'all ok') && echo "ok  aarch64 .so under qemu ($lvl)" || { echo "FAIL aarch64 .so host ($lvl)"; rc=1; }
    done
else echo "skip  aarch64 .so (no qemu-aarch64 / cross gcc / sysroot)"; fi
# structs by value in a Linux .so (r506 safe subset, r558 thunks): the shapes C and Firn share go straight to the Firn function;
# every other shape (float aggregates, 9-16 octet results, structs that do not fit the registers, structs over 16 octets)
# gets a C-ABI entry thunk (compiler/src/so_thunk.rs). The C hosts are compiled by gcc / aarch64-linux-gnu-gcc: their ABI is the reference.
for tgt in x86_64-linux aarch64-linux; do
    if [ $tgt = x86_64-linux ]; then HC=gcc; RUN=""; else
        command -v qemu-aarch64 >/dev/null && command -v aarch64-linux-gnu-gcc >/dev/null || { echo "skip  aarch64 struct .so"; continue; }
        HC=aarch64-linux-gnu-gcc; RUN="qemu-aarch64 -L /usr/aarch64-linux-gnu"; fi
    $HC -O1 -o "$D/hso_$tgt" tools/stack_e/host_struct_so.c -ldl || { echo "FAIL $tgt gcc host_struct_so"; rc=1; continue; }
    "$FIRNC" --shared --target=$tgt -o "$D/so_$tgt.so" tools/stack_e/lib_struct_so.fi || { echo "FAIL $tgt lib_struct_so"; rc=1; continue; }
    (cd "$D" && timeout 120 $RUN ./hso_$tgt ./so_$tgt.so 2>&1 | grep >/dev/null -c 'host_struct_so: all ok') && echo "ok  $tgt .so structs by value (shared shapes, no thunk)" || { echo "FAIL $tgt .so struct subset"; rc=1; }
    $HC -O1 -o "$D/hs_$tgt" tools/stack_e/host_struct.c -ldl || { echo "FAIL $tgt gcc host_struct"; rc=1; continue; }
    $HC -O1 -o "$D/hs2_$tgt" tools/stack_e/host_struct2.c -ldl || { echo "FAIL $tgt gcc host_struct2"; rc=1; continue; }
    for lvl in dev-fast release-fast; do
        "$FIRNC" --shared --target=$tgt --opt-level=$lvl -o "$D/st_$tgt.so" tools/stack_e/lib_struct.fi || { echo "FAIL $tgt .so lib_struct $lvl"; rc=1; continue; }
        (cd "$D" && timeout 120 $RUN ./hs_$tgt ./st_$tgt.so 2>&1 | grep >/dev/null -c 'host_struct: all ok') && echo "ok  $tgt .so structs by value, thunks ($lvl)" || { echo "FAIL $tgt .so struct thunks ($lvl)"; rc=1; }
        "$FIRNC" --shared --target=$tgt --opt-level=$lvl -o "$D/st2_$tgt.so" tools/stack_e/lib_struct2.fi || { echo "FAIL $tgt .so lib_struct2 $lvl"; rc=1; continue; }
        (cd "$D" && timeout 120 $RUN ./hs2_$tgt ./st2_$tgt.so 2>&1 | grep >/dev/null -c 'host_struct2: all ok') && echo "ok  $tgt .so float aggregates, mixed words, register overflow, results over 8 octets ($lvl)" || { echo "FAIL $tgt .so struct thunks 2 ($lvl)"; rc=1; }
    done
    # r577: v128 beyond the vector registers next to a struct that needs the thunk (copied from the C stack / a register to Firn's
    # stack area, 16 aligned); the C host is the reference
    $HC -O1 -o "$D/hv_$tgt" tools/stack_e/host_v128struct.c -ldl || { echo "FAIL $tgt gcc host_v128struct"; rc=1; continue; }
    for lvl in dev-fast release-fast; do
        "$FIRNC" --shared --target=$tgt --opt-level=$lvl -o "$D/v128st_$tgt.so" tools/stack_e/lib_v128struct.fi || { echo "FAIL $tgt .so lib_v128struct $lvl"; rc=1; continue; }
        (cd "$D" && timeout 120 $RUN ./hv_$tgt ./v128st_$tgt.so 2>&1 | tail -1 | grep >/dev/null -c 'ok  host_v128struct') && echo "ok  $tgt .so v128 beyond the vector registers next to a struct ($lvl)" || { echo "FAIL $tgt .so v128 + struct ($lvl)"; rc=1; }
    done
done
[ $rc = 0 ] && echo "RESULT g5: ok" || echo "RESULT g5: FAIL"
exit $rc
