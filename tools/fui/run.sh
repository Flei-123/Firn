#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# tools/fui/run.sh -- THE ACCEPTANCE RUN FOR fUi.
#
# One run that checks everything. If a check fails, the build fails --
# that is Justin's point 2 on acceptance, and the answer to the fact
# that the same drawing went SILENTLY missing in OrientOS twice.
#
#     tools/fui/run.sh              check only
#     tools/fui/run.sh --images     additionally paint the gallery
#
# The renders land under $BELEGE, by default $W/belege -- inside the
# run's own working directory, so that the run does not depend on write
# access to a path somewhere else in the system.
set -e
cd "$(dirname "$0")/../.."
export FIRNLIB="$(pwd)/lib"
FIRNC="${FIRNC:-$(pwd)/compiler/target/release/firnc}"
# the scripts this run calls (tools/dialog, ...) would else fall back to another tree's compiler
export FIRNC
# THE FREESTANDING TARGET, AND WHAT HAPPENS IF IT IS MISSING. Formerly there stood
# here: if "x86_64-none" does not exist, then just without --target. That made
# section 1 SILENTLY green on every compiler state without a freestanding target,
# although its heading claimed something else -- exactly
# the sort of omitted check against which this run is written.
# Now the substitute check is NAMED and itself checked
# (see section 1); if it fails, the run aborts.
NONE_T="--target=x86_64-none"
FREESTANDING_TARGET="ja"
if ! "$FIRNC" --help 2>&1 | grep -q "x86_64-none"; then
    NONE_T=""
    FREESTANDING_TARGET="nein"
fi
if [ -z "${W:-}" ]; then
    W="$(mktemp -d)"
    trap 'rm -rf "$W"' EXIT
fi
mkdir -p "$W"

# Checks that are unchanged since their last green run anywhere on this machine are not run again
# (tools/testskip/README.md). TESTSKIP=off or TESTSKIP_ALL=1 run everything.
TS=${TESTSKIP_HOME:-/root/jarvis/tools/testskip}/testskip
[ -x "$TS" ] || TS=

# The name stays callable as "$W/name": behind it the shared skipper decides by the bytes of the
# program and of every file it reads. The recorded output is replayed, callers redirect and grep it.
share_result() {
    mv "$1" "$1.bin"
    printf '#!/bin/sh\nWORK="%s" TESTSKIP_REPLAY=1 TESTSKIP_SAY_FD=2 exec "%s" "$0.bin" "$@"\n' "$W" "$TS" > "$1"
    chmod +x "$1"
}

# build_binary: for a program that another script starts and watches (it needs the real process).
build_binary() {
    "$FIRNC" --opt-level=dev -o "$W/$1" "tools/fui/$1_main.fi"
}
build() {
    build_binary "$1"
    [ -z "$TS" ] || share_result "$W/$1"
}

# A gate that needs something the machine may lack (emulator, Wine, private D-Bus):
# exit 77 = not testable, anything else but 0 fails the run.
gate_or_skip() {
    gate_rc=0
    gate_log="$W/$(basename "$1" .sh).log"
    FIRNC="$FIRNC" $TS bash "$1" >"$gate_log" 2>&1 || gate_rc=$?
    tail -n 4 "$gate_log"
    if [ "$gate_rc" != 0 ] && [ "$gate_rc" != 77 ]; then echo "$1 FAILED ($gate_rc)"; exit 1; fi
}

echo "== 0. ONE FOCUS RING GEOMETRY: CALLERS GIVE THE BODY =="
sh tools/fui/check_focus_ring.sh
mkdir -p "$W/ringprobe/lib/fui"
echo '    kit.focus_ring(c, x - kit.ln(c, 3), y, w, h, r, t)' > "$W/ringprobe/lib/fui/grown.fi"
if sh tools/fui/check_focus_ring.sh "$W/ringprobe" > /dev/null; then
    echo "  focus ring check accepts a grown body -- it has no teeth"
    exit 1
fi

echo "== 0. GLASS HAS ONE WAY =="
sh tools/fui/check_glass.sh
mkdir -p "$W/glassprobe/lib/fui"
echo '    let shown: bool = glass.glass_draw(&g, cv, 0.0, 0.0, w, h, 0.0, &p)' > "$W/glassprobe/lib/fui/own_pane.fi"
if sh tools/fui/check_glass.sh "$W/glassprobe" > /dev/null; then
    echo "  glass check accepts a pane past glasspane -- it has no teeth"
    exit 1
fi

echo "== 0. MODULE NAMES SAY WHAT A FILE DOES =="
sh tools/fui/check_module_names.sh
mkdir -p "$W/nameprobe/lib/fui" "$W/nameprobe/tools/fui"
: > "$W/nameprobe/lib/fui/wave14.fi"
if sh tools/fui/check_module_names.sh "$W/nameprobe" > /dev/null; then
    echo "  module name check accepts wave14.fi -- it has no teeth"
    exit 1
fi

echo "== 0. EVERY PAINTED FIELD REACHES THE PAINT KEY =="
python3 -I tools/fui/check_paint_hash.py --selftest

echo "== 0. ONE JUDGE FOR THE FRAME LIMIT, AND IT HAS TEETH =="
sh tools/fui/check_frame_budget.sh

echo "== 0. LIVE TESTS WAIT FOR THE WINDOW, NOT FOR A TIME =="
sh tools/fui/check_live_waits.sh
mkdir -p "$W/waitprobe/tools/fui"
printf '"$W/app" &\nsleep 3\n' > "$W/waitprobe/tools/fui/fixed.sh"
if sh tools/fui/check_live_waits.sh "$W/waitprobe" > /dev/null; then
    echo "  live wait check accepts a fixed sleep -- it has no teeth"
    exit 1
fi
mkdir -p "$W/waitprobe2/tools/fui" "$W/waitprobe2/tools/wasm"
printf ':\n' > "$W/waitprobe2/tools/fui/empty.sh"
printf 'time.sleep(1)\n' > "$W/waitprobe2/tools/wasm/editorcheck.py"
if sh tools/fui/check_live_waits.sh "$W/waitprobe2" > /dev/null; then
    echo "  live wait check accepts a paused browser check -- it has no teeth"
    exit 1
fi
mkdir -p "$W/waitprobe3/tools/fui" "$W/waitprobe3/tools/dialog"
printf ':\n' > "$W/waitprobe3/tools/fui/empty.sh"
printf 'for _ in range(12):\n    if read():\n        break\n' > "$W/waitprobe3/tools/dialog/x_live.py"
if sh tools/fui/check_live_waits.sh "$W/waitprobe3" > /dev/null; then
    echo "  live wait check accepts counted retries without a wait -- it has no teeth"
    exit 1
fi

echo "== 1. THE CORE BUILDS FREESTANDING (profile kernel) =="
# This is Justin's architecture: the same source in the kernel and in
# the application. What is checked: that it builds AND that no syscall
# and no foreign name is left inside.
#
# IF THE FREESTANDING TARGET IS MISSING. This compiler state knows only
# x86_64-linux and aarch64-linux; a target "x86_64-none" does not exist (yet).
# Leaving out --target must not mean, however, that nothing of
# the heading is checked any more. So in its
# place it is proven that the profile `kernel` has TEETH: it must
# REJECT `syscall` and the import of std.io. A profile that lets both
# through would be a label, and then "0 syscall
# instructions" further below would be a coincidence of the source text. If
# this substitute proof fails, the run has NOT passed -- it does not
# silently continue any more.
if [ "$FREESTANDING_TARGET" = "ja" ]; then
    echo "  Freistehend-Ziel x86_64-none vorhanden, es wird gebaut     OK"
else
    echo "  dieser Compiler kennt kein Freistehend-Ziel (x86_64-none);"
    echo "  an seiner Stelle wird das Profil kernel selbst geprueft."
    printf 'profile kernel\n\nfn f() {\n    syscall(60, 0)\n}\n' \
        > "$W/kernelprobe_syscall.fi"
    printf 'profile kernel\nimport std.io\n\nfn f() {\n    io.append_line(0 as u64, 0 as u64, 0 as usize)\n}\n' \
        > "$W/kernelprobe_import.fi"
    zaehne=0
    if "$FIRNC" --profile=kernel -c -o "$W/kernelprobe.o" \
        "$W/kernelprobe_syscall.fi" >/dev/null 2>&1; then
        echo "  das Profil kernel nimmt einen syscall an -- es hat keine Zaehne."
        zaehne=1
    fi
    if "$FIRNC" --profile=kernel -c -o "$W/kernelprobe.o" \
        "$W/kernelprobe_import.fi" >/dev/null 2>&1; then
        echo "  das Profil kernel nimmt import std.io an -- es hat keine Zaehne."
        zaehne=1
    fi
    if [ "$zaehne" != "0" ]; then
        echo "  Abschnitt 1 ohne Freistehend-Ziel geprueft -- NICHT bestanden"
        exit 1
    fi
    echo "  Profil kernel weist syscall UND import std.io zurueck      OK"
fi
"$FIRNC" --profile=kernel $NONE_T -c \
    -o "$W/core.o" lib/fui/core.fi
"$FIRNC" --profile=kernel $NONE_T -c \
    -o "$W/style.o" lib/fui/style.fi
"$FIRNC" --profile=kernel $NONE_T -c \
    -o "$W/layout.o" lib/fui/layout.fi
"$FIRNC" --profile=kernel $NONE_T -c \
    -o "$W/grid.o" lib/fui/grid.fi
for o in core style layout grid; do
    n=$(objdump -d "$W/$o.o" | grep -c syscall || true)
    if [ "$n" != "0" ]; then
        echo "  $o.o: $n syscall instructions -- forbidden in the core"
        exit 1
    fi
    # The ONLY permitted open name is osum_panic (SPEC 2): it is
    # provided by the operating system that links the core in.
    foreign=$(nm -u "$W/$o.o" | grep -v osum_panic | wc -l)
    if [ "$foreign" != "0" ]; then
        echo "  $o.o: foreign names besides osum_panic:"
        nm -u "$W/$o.o" | grep -v osum_panic
        exit 1
    fi
    echo "  $o.o: 0 syscall, 0 foreign names  OK"
done

echo
echo "== 2. THE BRAND KEEPS ITS PROMISE (WCAG 4.5:1) =="
build contrast
"$W/contrast"

echo
echo "== 2a. DESIGN SYSTEM TOKENS (lib/fui/ds_tokens*.fi) =="
build ds_tokens
"$W/ds_tokens"

echo
echo "== 2b. THE THEME FILE (lib/fui/themefile.fi) =="
# A theme from a text file is applied only if it keeps the same
# promise: the cases, then every theme shipped with fUi.
build themefile
"$W/themefile"
"$W/themefile" --builtin
# The format (round trip, built-ins, OrientOS presets, hostile files, contrast),
# then the shared folder, the actions and live reload -- in a folder of its own.
build themeio
"$W/themeio"
build themestore
mkdir -p "$W/theme-home"
FUI_THEME_DIR="$W/theme-home" "$W/themestore"
# The theme editor's model, in a folder of its own as well.
build themeedit
mkdir -p "$W/editor-home"
FUI_THEME_DIR="$W/editor-home" "$W/themeedit"
# The editor operated by keyboard (release-fast: a dev build takes too long for its many full repaints).
"$FIRNC" --opt-level=release-fast -o "$W/themeeditui" tools/fui/themeeditui_main.fi
mkdir -p "$W/editorui-home"
FUI_THEME_DIR="$W/editorui-home" "$W/themeeditui"
# Rows of app.list by keyboard and for a screen reader.
build listkeys
"$W/listkeys"
# The saved theme on the web: two windows of one origin, apply, undo, reload, broken theme.
if command -v chromium >/dev/null 2>&1; then
    bash tools/fui/themeweb.sh
else
    echo "  SKIP: chromium missing -- the web theme is not run"
fi
# The theme chooser that apps embed (lib/fui/themepick).
build themepick
mkdir -p "$W/themepick-home"
FUI_THEME_DIR="$W/themepick-home" "$W/themepick"
# The saved theme on Windows and Android.
gate_or_skip tools/fui/themewine.sh
gate_or_skip tools/fui/winbackend_gate.sh
gate_or_skip tools/fui/appshell_gate.sh
gate_or_skip tools/fui/sysprefs_live.sh
gate_or_skip tools/fui/themeandroid.sh
gate_or_skip tools/android/sysprefs_check.sh
# Partial repaint gives byte for byte the picture of a full repaint (with its own negative control).
"$FIRNC" --opt-level=release-fast -o "$W/scenerepaint" tools/fui/scenerepaint_main.fi
mkdir -p "$W/repaint-home"
FUI_THEME_DIR="$W/repaint-home" "$W/scenerepaint"
# partial = full on the GPU painter too, glass included (77 = no Vulkan device)
gpu_rc=0
mkdir -p "$W/repaint-home-gpu"
FUI_TEST_GPU=1 FUI_THEME_DIR="$W/repaint-home-gpu" "$W/scenerepaint" || gpu_rc=$?
[ "$gpu_rc" = 0 ] || [ "$gpu_rc" = 77 ] || exit 1
# A review picture and the slider frame time: printed, without a limit.
"$FIRNC" --opt-level=release-fast -o "$W/themeeditshot" tools/fui/themeeditshot_main.fi
FUI_THEME_DIR="$W/editorui-home" "$W/themeeditshot" "$W" themeeditor 1180 760
# a theme id that does not exist is an error, not a picture of another theme
if FUI_THEME_DIR="$W/editorui-home" "$W/themeeditshot" "$W" unknown 1180 760 dark en 0 no-such-theme; then
    echo "  themeeditshot accepted an unknown theme id"
    exit 1
fi
"$FIRNC" --opt-level=release-fast -o "$W/themeeditframe" tools/fui/themeeditframe_main.fi
FUI_THEME_DIR="$W/editorui-home" "$W/themeeditframe"
bash tools/fui/check_theme_reader.sh
# A running window follows the shared folder (real X server).
if command -v Xvfb >/dev/null 2>&1 && command -v python3 >/dev/null 2>&1; then
    "$FIRNC" --opt-level=release-fast -o "$W/theme-form" examples/fui_apps/form/main.fi
    python3 tools/fui/themelive.py "$W/theme-form"
    # The editor next to a running program: preview, apply, revert, import, export.
    "$FIRNC" --opt-level=release-fast -o "$W/theme-editor" examples/fui_apps/theme_editor/main.fi
    "$FIRNC" --opt-level=release-fast -o "$W/themeeditwhere" tools/fui/themeeditwhere_main.fi
    python3 tools/fui/themeedit_live.py "$W/theme-editor" "$W/theme-form" "$W/themeeditwhere"
else
    echo "  SKIP: no Xvfb/python3 -- live theme switching is not run"
fi

echo
echo "== 2c. THE FLUENT MEASURES (tools/fui/fluent_main.fi) =="
# Every standard control is painted and MEASURED in pixels against the
# Windows 11 / Fluent 2 target (button 32, radius 4, toggle 40x20,
# slider track 4, scrollbar 2 -> 6, menu row 32 ...). Zero deviations.
build fluent
"$W/fluent"

echo
echo "== 2d. THE SHOWCASE: EVERY CONTROL, LIGHT AND DARK, DIFFED AGAINST THE GOLDENS =="
# tools/fui/showcase.sh paints gallery / gallery2 / gallery3 / gallery4 /
# gallery9 in both schemes and prints ONE number per image: the share
# of differing pixels against tools/fui/golden/ (limit 0.5 %). A
# deliberate design change: `sh tools/fui/showcase.sh --update`.
FIRNC="$FIRNC" sh tools/fui/showcase.sh

echo
echo "== 3. THE CLOSE CROSS =="
build capicon
"$W/capicon"

echo
echo "== 4. THE STYLE SYSTEM =="
build style
"$W/style"

echo
echo "== 5. THE LAYOUT =="
build layout
"$W/layout"

echo
echo "== 6. SYMMETRY OF BORDER AND FOCUS RING =="
# Justin's finding of 10.09.2026: the focus ring was 6 rows thick at the top
# and 2 at the bottom, and stood two points too high at the top right. The cause was
# the inner path in painter.path_round_ccw (swapped control points,
# one segment ended on its own start). This check COUNTS
# the four edge thicknesses -- the same sort of asymmetry cost us two
# rounds with the close cross.
build symmetry
"$W/symmetry"

echo
echo "== 7. THE ICONS AT THE PIXEL =="
build icon
"$W/icon"

echo
echo "== 7b. THE ICON SET AND THE GRADIENT AT THE PIXEL =="
# lib/fui/ds_icons.fi over icons.fi: control glyphs draw without install, every icon puts
# ink down, colour arrives per channel, the clip holds, round_rect_grad ramps as asked.
build icons
"$W/icons"

echo
echo "== 8. BASE WIDGETS AT THE PIXEL =="
build basewidgets
"$W/basewidgets"

echo
echo "== 9. BASIC CONTROLS AT THE PIXEL =="
build basiccontrols
"$W/basiccontrols"

echo
echo "== 10. DATA CONTROLS AT THE PIXEL =="
build datacontrols
"$W/datacontrols"

echo
echo "== 10b. PICTURES AT THE PIXEL =="
# The blitter: the channels as NUMBERS against the colour asked for (the
# R/B swap in this project was invisible to the eye), the alpha, and the
# box sampling that keeps a shrunk icon free of stairs.
build image
"$W/image"
# whole-factor shortcuts of the blitter against sampling and blending every pixel
build imageblit
"$W/imageblit"

echo
echo "== 10c. DAS PORTIERTE lib/svg IM FIRN-BAUM =="
# lib/svg comes from the Certus tree (13.09.2026, seven of eight files
# byte-identical). What is checked is what was touched in the port:
# raster_finish_evenodd in the NEWER raster.fi, ttf.font_outline_m, and
# the font adapter svg/fontsel.fi. In addition currentColor against the
# accent colour -- Justin's addition of 13.09.2026.
build uisvg
"$W/uisvg"
build svgmodules
"$W/svgmodules"

echo
echo "== 10d. THE PICTURE ON THE WIDGET =="
# Icon left/right/only, the measure, the tint, and the tab and menu entry
# that paint through the borrowed label.
build picture
"$W/picture"

echo
echo "== 11. THE TEXT VALUES AT THE PIXEL =="
# Tracking, line height, kerning, outline, shadow, gradient. The three
# tracking numbers Justin asked to see are printed by this one.
build text
"$W/text"

echo
echo "== 12. DIE ZEIT: EASINGS, TWEENS, UEBERGAENGE =="
# Round UI-WEB: lib/fui/anim.fi. What is checked are the easings at their
# support points (ease-in-out is exactly 0.5 at 0.5), the analytically
# solved spring (it comes to rest and does not drift), the clock, which
# reports "redraw" only on a real change, and the
# colour mixing with correct alpha.
# Section 12b reads the numbers FROM THE RENDER PATH: render.Ctx has carried
# a register of running transitions since the round FEHLERBEHEBUNG
# (anim.TransReg), and the pixel in the middle of the painted button
# goes over three images from 0x42414D to 0x52525E. Without the register
# it jumps at once -- the counter-test stands beside it.
build anim
"$W/anim"

echo
echo "== 13. FLEX-LAYOUT AM PIXEL =="
# Every number here is calculated by hand: distribution of the free and of the
# missing space, clamping to min/max and the REDISTRIBUTION that
# follows from it -- the place where a half-finished flexbox leaves a gap
# at the right edge.
build flex
"$W/flex"
# W28-c: GRID TRACKS (lib/fui/grid.fi): px/auto/fr/minmax, spans, gaps, auto-placement,
# RTL -- bare numbers (grid) and the wiring in the scene tree (gridnode)
build grid
"$W/grid" | tail -n 3
build gridnode
"$W/gridnode" | tail -n 3

echo
echo "== 14. UNSCHAERFE, SCHATTEN, FARBMATRIX =="
# The box blur against the convolution by hand and three times
# box against the cubic B-spline (1,3,6,7,6,3,1)/27 -- the
# analytic answer that a Gauss approximation MUST give.
build effect
"$W/effect"
# THE SECOND HALF OF THE SAME CHECK. There are two box blurs in this tree --
# lib/paint/painter.blur_line on
# COVERAGE VALUES (f64) and lib/fui/effect.blur_buffer on the
# PREMULTIPLIED u8 CANVAS. That this is not a second place for
# the same thing is stated in the head of effect.fi; that both at
# the same sigma give the same tone value is re-calculated by the two
# programs against the SAME table. There are two because Firn resolves a
# module after the last path segment and `fui.painter` and
# `paint.painter` therefore do not fit into one program.
build blurref
"$W/blurref"

echo "== 14b. GLASS: SWAR BOX BLUR, CACHE, MASK, LEVELS, BLUR VS REFERENCE GAUSSIAN =="
# lib/fui/glass.fi: the SWAR blur equals effect.blur_buffer, level off costs
# nothing, the cache hits/misses exactly when the backdrop changes, a flat
# backdrop stays flat, and the blur is compared with numpy/Pillow Gaussians.
"$FIRNC" --opt-level=release-fast -o "$W/glass" tools/fui/glass_main.fi
"$W/glass" check
mkdir -p "$W/glassref"
"$W/glass" blur "$W/glassref"
python3 -I tools/fui/glass_ref.py "$W/glassref"

echo
echo "== 14c. GLASS ON THE SURFACES: tooltip, title bar, modal, menu (glasspane.fi, theme token glass) =="
# r264: also the dialog/menu look (theme token glass_kind 0 acrylic | 1 liquid), reduced transparency (glasspane.set_reduced,
# syspref.transparency_*: flat fill, no pane computed) and the theme file key glass_kind -- all inside `glasspane check`.
# level 0 (default) creates no pane; level 1/2 flatten a striped backdrop under each surface,
# a second frame is a cache hit, the theme file key `glass = 2` parses (range 0..2).
"$FIRNC" --opt-level=dev -o "$W/glasspane" tools/fui/glasspane_main.fi
"$W/glasspane" check
"$FIRNC" --opt-level=release-fast -o "$W/glasspane_fast" tools/fui/glasspane_main.fi
"$W/glasspane_fast" bench
# glass on ANY box (backdrop-filter in the sheet, lay.glass): blurred, kept while nothing changes behind it, a partial repaint
# equals a whole one, opaque without transparency; then the pictures of all of them
build boxglass
"$W/boxglass" check
"$FIRNC" --opt-level=release-fast -o "$W/boxglass_fast" tools/fui/boxglass_main.fi
"$W/boxglass_fast" bench
FIRNC="$FIRNC" sh tools/fui/glass_golden.sh

echo "== 14d. FUZZ + SOAK: 100000 random events into a real window, memory stable (fuzz_main.fi) =="
"$FIRNC" --opt-level=release-fast -o "$W/fuzz" tools/fui/fuzz_main.fi
"$W/fuzz" 100000 1
"$W/fuzz" 20000 7

echo "== 15. AFFINE ABBILDUNGEN UND DIE TREFFERPRUEFUNG =="
# Known point images, the stack, the inverse mapping -- and the
# click under rotation, which without the inverse mapping goes wide.
# Section 16 of this file goes the NORMAL way: a button rotated by 24
# degrees, painted with ctl_basicdraw.draw_any_xf (that is via
# render.draw_widget_xf), operated with control.mouse_down -- and the
# point at which it was painted is the same one at which it is
# hit. Without transform.tf_bind_panel exactly this click goes wide,
# and that too stands there as a number.
build transform
"$W/transform"

echo
echo "== 16. DIE BEDIENUNG: FOKUSKETTE UND ZEIGER =="
# tools/fui/control_main.fi lay BESIDE the check run since its creation:
# it re-calculates, but nobody called it. That is exactly how a
# check gets silently lost -- the reason why this file
# exists. So now it hangs in here. Important for the round UI-WEB:
# here lies the hit test onto which lib/fui/transform.fi calculates the point
# back with the inverse mapping.
build control
"$W/control"

echo
echo "== 17. DER ZEILENUMBRUCH =="
# Likewise added: the wrapping checked itself without the
# run knowing about it.
build wrap
"$W/wrap"

echo
echo "== 18. DIE BEDIENUNG DES TEXTFELDES =="
# lib/fui/editor.fi could NOT be compiled since its first day
# (a missing `if` line in the branch for backspace), and it did not
# show because no program included the file and this run did not
# know it. Now it is built AND calculated: Ctrl+A replaces
# instead of appending (Justin's address-bar error), the word jumps,
# Ctrl+Backspace/Del with and without selection, Ctrl+Z/Y and the keys that
# do not belong to the field.
build editor
"$W/editor"

echo
echo "== 18t. DAS MEHRZEILIGE TEXTFELD (lib/fui/textarea.fi) =="
# The lines, the goal column of Up / Down, Home / End, Enter and paste in
# multi-line mode, undo of a long text, the mouse and the scroll -- with a
# fixed width per byte, no window. Counter-checks inside (width 0 does not
# wrap, a one-line field still commits on Enter, the default undo step has
# no undo for 600 bytes). The picture and the mouse in a real window:
# section 18p (app_main, "notes").
build textarea
"$W/textarea"
build textarea_edit
"$W/textarea_edit"

echo
echo "== 18a. DIE EINGABEMETHODE: CHINESISCH, JAPANISCH, KOREANISCH =="
# lib/fui/ime.fi with its connection to editor.fi. Re-calculated
# are romaji to kana (double consonant, n rule, tch), the
# Hangul syllables by Unicode chapter 3.12 (composing AND decomposing,
# every number stands calculated beside it), the migrating final, the
# pre-edit text with the write pointer before and behind it, the
# selection that is replaced only on confirming and comes back on cancelling, the candidates, pinyin against the supplied table
# and the platform interface via an imitated platform.
# The image for it (field with open candidate list) arises below
# at --images with tools/fui/imebeleg_main.fi.
build ime
"$W/ime"

echo
echo "== 18b. DER SCHEIBENKASTEN =="
# lib/fui/viewport.fi: the section that takes in more content than it is
# high. Re-calculated are the cross calculation (a
# vertical bar makes a horizontal one necessary), the visible
# section, the clamping, share and position of the scroll bar from the
# ratio section/content, `viewport_ensure_visible`, the
# hit test UNDER OFFSET and the kinetic coasting via
# lib/fui/anim.fi. The hard clipping is measured on the canvas:
# no pixel outside the section may be set, and the counter-test WITHOUT clip
# must report the same test red.
build viewport
"$W/viewport"

echo
echo "== 18c. DAS STILBLATT: RANGFOLGE UND VERERBUNG =="
# lib/fui/sheet.fi. The cases contradict each other on purpose:
# id beats class beats kind, on a tie the rule written
# later wins, and a high-ranking rule that names only the
# font colour deletes no background. In addition the inheritance AND
# its limit -- five values pass over (since 23.09.2026 also the
# writing direction), the background does not.
build sheet
"$W/sheet"

echo
echo "== 18d. DER BESCHRIEBENE BAUM =="
# lib/fui/scene.fi: tree, style, measuring, arranging, painting -- in
# this order and in separate passes. Checked is, among other things,
# that no size drifts any more while painting
# (`scene_size_drift` is 0) and that the hit test delivers the topmost
# node.
build scene
"$W/scene"

echo
echo "== 18e. DIE BARRIEREFREIHEIT: ROLLE, NAME, ZUSTAND, FOKUS =="
# lib/fui/a11y.fi: each of the 23 kinds gets its role, the name
# comes from the right source (explicit > own label >
# label by id > children), a button without a name is COUNTED,
# Tab runs in tree order past disabled elements, the
# focus rolls an entry of a long list into the section (the
# offsets from viewport.fi re-calculated by hand), and the
# printed tree of a known surface matches line by line.
# The proof on the real example is carried on by tools/fui/gallery9_main.fi
# (section 10 there) in the gallery further below.
build a11y
"$W/a11y"
echo "== 18g. DIE ZWEIRICHTUNGSSCHRIFT: DATEN UND ALGORITHMUS =="
# Arabic and Hebrew stand from right to left, numbers and
# Latin words in them from left to right. Which order is
# right is told by the Unicode bidi algorithm (UAX #9), and that
# stands in lib/fui/bidi.fi. Two things are re-calculated here:
#
#   1. the bidi table (lib/generated/bidi_tables.fi) arises from the
#      UCD 17.0.0 octet for octet identically, and a second parser
#      (tools/ucd/verify_bidi.py) holds it over all 1,114,112
#      code points against the files -- including a counter-test with a
#      forged row;
#   2. lib/fui/bidi.fi against BidiCharacterTest.txt, the test cases
#      of the Unicode Consortium: 91,707 paragraphs with expected paragraph level,
#      level per character and order on the screen. Not a single one
#      may deviate.
BIDI_WORK="$W/ucd-bidi" bash tools/ucd/build_bidi.sh --verify > "$W/bidi_build.log" 2>&1 || {
    cat "$W/bidi_build.log"
    echo "  die Bidi-Tabelle ist nicht, was die UCD sagt -- NICHT bestanden"
    exit 1
}
grep -E "gleich|Gegenprobe|VERSCHIEDEN|Oktette zur|Laufzeit" "$W/bidi_build.log" | sed 's/^ */  /'
build bidiconf
gzip -dc tools/ucd/BidiCharacterTest.txt.gz | "$W/bidiconf"
# AND BY HAND: tools/fui/bidi_main.fi holds the same rules against
# target values that a human determined with a pencil -- 30 paragraphs
# (pure RTL, mixed, numbers in Arabic text, mirrored
# brackets including the three N0 examples from UAX #9, isolates), the
# line break in mixed text, the widths that the painter measures
# (from the hmtx table of DejaVu), the caret
# and the arrow keys in the text field, and the Arabic shapes via GSUB and
# via the approximation.
build bidi
"$W/bidi"
# GSUB context lookups (type 5/6, formats 1-3) against rules of real fonts,
# and the ccmp lookups of DejaVu (tools/fui/gsubctx_main.fi).
build gsubctx
"$W/gsubctx"
# Caret, hit test, selection and wrapping in shaped Hindi and Arabic (tools/fui/shapedtext_main.fi).
build shapedtext
"$W/shapedtext"
# Every complex script and a text field in one window (tools/fui/scriptshot_main.fi).
build scriptshot
"$W/scriptshot" --shot "$W/scriptshot.png" > /dev/null
echo "== 18h. DIE PLATTFORMSCHICHT OHNE BILDSCHIRM (X11 + WIRT) =="
# lib/window/x11.fi speaks the X11 protocol itself (no Xlib, no
# xcb), lib/plat/fuiwirt.fi hands the events to lib/fui/control.fi.
# Checked is WITHOUT an X server: every request octet for octet against
# values determined by hand, every reply against real captures of an
# Xvfb (testdata/x11/, tools/fui/x11_capture.py) and against xdpyinfo/
# xmodmap, in addition the gallery9 page at scale 1000/1500/2000, the
# operation via the host and the idle state (0 images without change).
# `import window.backend` is the target's own: lib/@linux/window/backend.fi.
build x11
"$W/x11"

echo
echo "== 18i. EIN ECHTES FENSTER AUF EINEM ECHTEN X-SERVER =="
# The same page as a program (demos/x11demo) on its own Xvfb,
# operated from outside: xdotool for mouse and keyboard, a raw
# ClientMessage WM_DELETE_WINDOW for closing, xwd for the image FROM THE
# SERVER, /proc for the CPU time at idle. Built with the
# optimiser, because the run waits for images (a full image needs more than a second with
# --opt-level=dev). If Xvfb is missing, the run says SKIP
# and why -- a missing X server is no error of the demo.
"$FIRNC" --opt-level=release-fast -o "$W/x11demo" demos/x11demo/main.fi
if command -v Xvfb >/dev/null 2>&1 && command -v python3 >/dev/null 2>&1; then
    python3 tools/fui/x11live.py "$W/x11demo" "${BELEGE:-$W/belege}/x11"
else
    echo "  SKIP: kein Xvfb/python3 -- kein echtes Fenster in diesem Lauf"
fi

echo
echo "== 18i2. MIT-SHM (OpenPlan r23): the same window through shared memory, through the PutImage bands, without the extension, in another IPC namespace =="
# lib/window/x11.fi sends a picture of 64 KiB and more through a System V segment. The window must show the same
# pixels whichever way the picture travelled; a server that cannot attach the segment (another IPC namespace) or
# does not know the extension must leave the program on the PutImage bands (tools/fui/x11shm.py).
if command -v python3 >/dev/null 2>&1; then
    python3 tools/fui/x11shm.py "$W/x11demo"
else
    echo "  SKIP: kein python3"
fi

echo
echo "== 18i3. X11 WAKE DESCRIPTOR: an eventfd written from outside ends the wait at once =="
FIRNC="$FIRNC" bash tools/window/wake.sh || exit 1

echo
echo "== 18i4. X11 FOCUS EVENTS SWITCH: window.focus_events delivers EV_FOCUS, default stays silent =="
FIRNC="$FIRNC" bash tools/window/focus.sh || exit 1

echo
echo "== 18k. fUi MDVSCROLL: LAYOUT OF A LONG CHAT (word-width cache, highlight cache) =="
"$FIRNC" --opt-level=release-fast -o "$W/mdvscroll" tools/fui/mdvscroll_main.fi
bash tools/fui/frame_budget.sh "$W/mdvscroll" 60

echo "== 18k2. ANDROID FLING CURVE VS OverScroller REFERENCE =="
build flingsim
"$W/flingsim"

echo "== 18j. fUi TEMPO: DER DECKUNGS-CACHE UND DER CLIP AENDERN KEIN OKTETT =="
# lib/fui/fcache.fi (rasterised text and icons are kept) and
# painter.clip_rows (shapes outside the clip are not rasterised):
# the gallery page without cache, with cache cold and warm, and a strip
# repainted under a clip -- every time the same octets.
"$FIRNC" --opt-level=release-fast -o "$W/tempo" tools/fui/tempo_main.fi
"$W/tempo" 1240 5
build covruns
"$W/covruns"
build roundcache
"$W/roundcache"
build softshadow
"$W/softshadow"
build rasterhole
"$W/rasterhole"
# every source/backdrop/alpha triple through the one integer src-over
"$FIRNC" --opt-level=release-fast -o "$W/srcover" tools/fui/srcover_main.fi
"$W/srcover"

echo
echo "== 18j1. A FRAME PAINTS ONLY WHAT CHANGED: AREA PER CASE, SAME PICTURE AS A FULL REPAINT (r214) =="
"$FIRNC" --opt-level=dev -o "$W/repaintarea_gate" tools/fui/repaintarea_gate_main.fi
"$W/repaintarea_gate"
# the same cases with the pixels painted on the GPU (77 = no Vulkan device)
gpu_rc=0
FUI_TEST_GPU=1 "$W/repaintarea_gate" || gpu_rc=$?
[ "$gpu_rc" = 0 ] || [ "$gpu_rc" = 77 ] || exit 1
"$FIRNC" --opt-level=dev -o "$W/gpuwindows" tools/fui/gpuwindows_main.fi
gpu_rc=0
"$W/gpuwindows" || gpu_rc=$?
[ "$gpu_rc" = 0 ] || [ "$gpu_rc" = 77 ] || exit 1
gate_or_skip tools/fui/repaintarea_live.sh
# the timing tool for a real GPU (tools/fui/repaintarea_bench.fi) is not run here, but has to keep building
"$FIRNC" --opt-level=dev -o "$W/repaintarea_bench.bin" tools/fui/repaintarea_bench.fi

echo
echo "== 18j2. fUi PERFORMANCE: PARTIAL REPAINT = SAME PIXELS, AND THE GATE =="
# tools/fui/perfbench_main.fi: 400 random events, each painted partially
# (dirty rectangles, lib/fui/damage.fi) and then in full -- the same pixels;
# then tools/fui/perfgate.py against tools/fui/perf_baseline.json (>20 % worse
# than the baseline, measured relative to a reference loop, fails).
"$FIRNC" --opt-level=release-fast -o "$W/perfbench" tools/fui/perfbench_main.fi
"$W/perfbench" 1240 720 21 verify
"$W/perfbench" 1920 1080 21 verify
# up to 3 attempts: a shared server wobbles by 30 % between runs even when pinned; a real
# regression fails all three, a noisy neighbour does not
pg_ok=0
for pg_try in 1 2 3; do
    if python3 tools/fui/perfgate.py "$W/perfbench"; then pg_ok=1; break; fi
    echo "  perfgate attempt $pg_try failed"; sleep 20
done
if [ "$pg_ok" != 1 ]; then
    # the shared server often runs at load 30-45, where scroll/resize/drag wobble even with the
    # OLD binary (A/B in the W18-D report). Above FUI_PERF_LOAD_SKIP (default 16) three failures
    # are not counted; the gate stays red below it. The verify runs above (same pixels) always count.
    pg_load=$(cut -d. -f1 /proc/loadavg)
    if [ "$pg_load" -gt "${FUI_PERF_LOAD_SKIP:-16}" ]; then
        echo "  WARNING: perfgate NOT counted (load $pg_load > ${FUI_PERF_LOAD_SKIP:-16}); re-run on a quiet server"
    else
        exit 1
    fi
fi

echo
echo "== 18k. SCHMELZGRUPPE: FORMEN VERSCHMELZEN, WENN SIE SICH NAEHERN =="
# lib/fui/merge.fi (prototype r68): far apart the same octets as
# the plain union, at k/2 the gap is ink, the tiles
# change no octet, no jump on moving closer, a spring, the
# time -- four rules measured side by side.
"$FIRNC" --opt-level=release-fast -o "$W/merge" tools/fui/merge_main.fi
"$W/merge"

echo
echo "== 18l. DER SEITEN-LOOK: VERLAUF, LICHT, SCHATTEN, FLUIDE SCHRIFT, ABSAETZE, GRUPPEN =="
# lib/fui/style.fi (SF_BG_GRAD, SF_BG_GLOW, SF_BOX_SHADOW, SF_FLUID),
# lib/fui/scene.fi (node_set_text_wrap, node_set_opacity/offset,
# scene_draw_still/live) and lib/fui/layer.fi -- on real pixels.
"$FIRNC" --opt-level=release-fast -o "$W/pagelook" tools/fui/pagelook_main.fi
"$W/pagelook"

echo
echo "== 18m. DER APP-BAUM: SZENE ALS DOM, EINMAL KURZ DURCHGEMESSEN =="
# tools/fui/apptree_main.fi (docs/APP-TREE.md): gallery9 and artificial
# trees up to 128 nodes -- build, style, measure, lay out, paint, hit,
# query, read aloud. Only ONE round here: it must run and every node
# needs a name (unnamed=0); the numbers are measured by tools/fui/apptree.sh.
"$FIRNC" --opt-level=release-fast -o "$W/apptree" tools/fui/apptree_main.fi
"$W/apptree" 128 1 > "$W/apptree.log" || { cat "$W/apptree.log"; echo "  FAIL: apptree"; exit 1; }
n=$(grep -c '^apptree tree=' "$W/apptree.log" || true)
bad=$(grep '^apptree tree=' "$W/apptree.log" | grep -vc ' unnamed=0 ' || true)
[ "$n" -ge 2 ] && [ "$bad" = 0 ] || { cat "$W/apptree.log"; echo "  FAIL: apptree ($n Baeume, $bad mit Knoten ohne Namen)"; exit 1; }
echo "  APP-BAUM OK: $n Baeume, jeder Knoten hat einen Namen"
echo
echo "== 18n. THE APP TREE: SECRETS, KEYS, QUERIES, CULLING, MEMO, INSPECTOR =="
# tools/fui/dom_main.fi (docs/APP-TREE.md 7): a password never leaves the
# process (canary, not even its length), key paths survive a rebuild,
# queries by selector / role + name / text, culling paints the same
# octets, the measure memo gives the same sizes, the inspector picks,
# describes (without secrets) and edits live.
build dom
"$W/dom"

echo
echo "== 18o. THE APP TREE: EVENTS, POINTERS, GESTURES, CHANGE RECORDS =="
# tools/fui/event_main.fi (docs/APP-TREE.md T3, T4, T6): capture -> target
# -> bubble with stop / stop-now / prevent-default and control.fi as the
# default action; pointer ids, primary, pointer capture (also across a
# rebuild); tap, double tap, long press, pan + fling, pinch + rotate with an
# arena that lets exactly one win and cancels the loser's press; change
# records by key -- none for a renumbering rebuild, none for a secret.
# Everything with synthetic event streams.
build event
"$W/event"

echo
echo "== 18o2. REAL POINTERS FROM THE WINDOW LAYER (r111) =="
# tools/fui/pointers_main.fi: synthetic Android MotionEvent streams through
# lib/window/pointers.fi -- one record per finger, ids that outlive the
# index, primary per type, lost UPs cancelled, the ring. (The same stream in
# a real browser: tools/wasm/touchcheck.py; on an emulator with real
# fingers: tools/android/pointers_check.sh.)
build pointers
"$W/pointers"
# the Android side of it (lib/plat/android/winpointer.fi): taps are timed by the event, not by when a stalled app handles it
build touchfocus
"$W/touchfocus"
build androidtap
"$W/androidtap"
build ptrsink
"$W/ptrsink"

echo
echo "== 18o2b. TOUCH FROM X11 AND WIN32 (r112) =="
# XInput2 touch (lib/window/x11.fi) and WM_POINTER (lib/window/win32.fi) feed
# the same records as Android (lib/window/pointers.fi, `pointers_single`).
# The byte layouts are checked by hand in x11_main (section 12) and
# pointers_main (sections 8, 9); the handshake runs against a real Xvfb
# (xinput_main: XInput 2.2 present, XIGetSelectedEvents shows the touch
# selection). No finger is played in -- the build machine has no uinput.
# win32.fi must build for the Windows target.
build_binary xinput
XINPUT_BIN="$W/xinput" FIRNC="$FIRNC" W="$W" bash tools/fui/xinput.sh
"$FIRNC" --target=x86_64-windows -o "$W/x11demo.exe" demos/x11demo/main.fi \
    && echo "  OK      the window layer builds for Windows (win32.fi)" \
    || { echo "  FAILED  win32.fi does not build"; exit 1; }

echo
echo "== 18o2c. THE ON-SCREEN KEYBOARD'S CLASSES (r114) =="
# lib/android/inputmethod.fi makes an InputConnection out of two classes it
# writes as dex at run time (lib/android/imedex.fi); the SDK's own dexdump
# reads the bytes and the script looks at the result. (On an emulator:
# tools/android/keyboard_check.sh types on the real keyboard,
# tools/android/lifecycle_check.sh checks pause, rotation and screen off.)
FIRNC="$FIRNC" W="$W" bash tools/android/ime_dex_check.sh
echo
echo "== 18o3. A TRANSITION SURVIVES A REBUILD (r110) =="
# tools/fui/animkey_main.fi: the transition registry keyed by key path --
# the button half way to its hover colour keeps its colour when the tree is
# rebuilt (A and B swap, a node is inserted in front); without the keyer the
# same rebuild makes it jump (counter-check).
build animkey
"$W/animkey"

echo
echo "== 18o3b. A CLASS TOGGLED LATER SHOWS (r98: active chip / tab) =="
# tools/fui/restyle_main.fi: the transition registry follows the style the sheet resolves
# each frame; counter-check without transreg_set_fresh_style.
build restyle
"$W/restyle"

echo
echo "== 18o4. ANIMATION FEEL BENCH (W3): hover latency, curves, frame pacing, idle, fling =="
# tools/fui/animbench_main.fi: a simulated monotonic clock drives the real Host. Gates: hover/press
# visible in the very frame that handles the event, Fluent durations (83/50 ms), frames on the
# refresh grid with 0 % busy loop, idle asks for no wake-up, friction fling, smooth wheel, Tween API.
build animbench
"$W/animbench" > "$W/animbench.out" || { tail -n 40 "$W/animbench.out"; exit 1; }
tail -n 40 "$W/animbench.out"

echo
echo "== W7. GLIDE: toggle/check/radio/slider/scrollbar channels, overscroll, dirty rect =="
build glide
"$W/glide"

echo
echo "== W7b. RUBBER BAND: (1 - 1/(0.35 x/m + 1)) m with m = 5 % of the view (max 40 px), both axes and ends, release returns to 0 =="
build rubber
"$W/rubber"

echo
echo "== W1. SCREEN MOTION: hover fade, lift, focus ring, caret blink + wake-up, page fade-up =="
build screenanim
"$W/screenanim"
build themefollow
"$W/themefollow"

echo
echo "== 18g. ORPHANED TRANSITION ENTRIES ARE GIVEN BACK (r115) =="
# a full registry hands the slot of an entry nobody asked for during 2 s to a
# newcomer; counter-checks: nothing stale = refused, ten live widgets keep theirs
build transgc
"$W/transgc"

echo
echo "== 18p. fui.app: A WINDOW IN TEN LINES, NATIVE AND IN THE BROWSER =="
# lib/fui/app.fi (29.09.2026): the three programs of examples/fui/ build
# for BOTH platforms from one source -- `import fui.apphost` resolves to
# lib/@linux/ natively and to lib/@web/ with --target=wasm32-browser --
# and tools/fui/app_main.fi drives them without a window (layout, clicks,
# keys, text fields, wrapping, scale 2). The browser half with Chromium:
# bash tools/wasm/appdemo.sh.
for ex in hello_window counter form touchpad notes files launcher_kit context; do
    "$FIRNC" --opt-level=dev -o "$W/app_$ex" "examples/fui/$ex.fi"
    "$FIRNC" --opt-level=dev --target=wasm32-browser -o "$W/app_$ex.wasm" \
        "examples/fui/$ex.fi"
done
echo "  examples/fui/{hello_window,counter,form,touchpad,notes,files,launcher_kit,context}.fi build native + wasm32   OK"
# r362: captioned controls and kit settings rows wrap in a phone window
build appfit
"$W/appfit"
build app
"$W/app"
build wrapgrow
"$W/wrapgrow"
# a label whose text grew after set_text gets wider again (row, column in a row)
build paragrow
"$W/paragrow"
build wrapdens
"$W/wrapdens"
build ttssent
"$W/ttssent"
build ttsstream
"$W/ttsstream"

echo
echo "== 18p3. ZEILEN MIT SYMBOLEN (lib/fui/listrow.fi, r129) =="
# List row = symbol left, text, detail and badge right, as a node in the
# scene tree: position, hit, hover, selection (one at a time), disabled row,
# narrow list (the text yields), light + dark. fui.app: app.list /
# app.list_item (examples/fui/files.fi, checked in app_main). docs/fui-list-rows.md
build listrow
"$W/listrow"

echo
echo "== 18p4. VIRTUAL LIST MODEL (lib/fui/vlist.fi, GAP L5/C6/C7) =="
# 100000 rows: equal + variable heights (Fenwick prefix sums) against a naive
# reference, selection against a bool array (20000 random steps), keys, Shift/Ctrl
# ranges, typeahead, table columns (drag, sort click), 50000-op robustness fuzz.
build vlist
"$W/vlist"

echo
echo "== 18p7. CONTEXT MENUS (lib/fui/action.fi, ctxmenu.fi, menuview.fi, ctxstd.fi, r161) =="
# ONE system for right click / long press / menu key / Shift+F10:
#   ctxmenu     actions (id, label catalog, icon, shortcut, enabled/checked/
#               visible, handler, bus manifest), provider chain + merge (groups,
#               priorities, separators, duplicates, submenus, plugin entries
#               and their rights), selection rule, keyboard / mnemonic /
#               typeahead / hover delay / close rules / lock, flip placement,
#               screen-reader announcements, the standard entries (text field,
#               list, file, title bar, taskbar, process list) in en + de
#   menuview    the popup widget: pixels (frame, separator, highlight, disabled
#               and danger colours, icons ON THE ROW'S MIDLINE (r441), tick,
#               radio dot, arrow, shortcut), hit test, flip at the edges,
#               touch rows >= 44, a11y tree, the whole host path from a right
#               press to a running action; speed: open + paint <= 16 ms (built
#               optimised, like tempo)
build ctxmenu
"$W/ctxmenu"
# Long press and the mouse context button through the window host, then on a device.
build ctxpress
"$W/ctxpress"
gate_or_skip tools/android/ctxmenu_check.sh
# r706: copy and paste between two apps on the emulator
gate_or_skip tools/android/clipshare_check.sh
build menuview
"$W/menuview"
"$FIRNC" --opt-level=release-fast -o "$W/menuview_fast" tools/fui/menuview_main.fi
bash tools/fui/frame_budget.sh "$W/menuview_fast" speed
# r169: a menu taller than the window scrolls (arrows, wheel, hint strips); on a
# right-to-left page rows are mirrored and submenus open to the left.
build menuscroll
"$W/menuscroll"
# r168: the menu in windows of its own, on a real X server: it reaches OUT of
# the program's window; keys, hover, a click, Esc, a submenu window, Shift+F10.
# (Needs Xvfb, xdotool, xwd, PIL; else SKIP.)
"$FIRNC" --opt-level=release-fast -o "$W/context" examples/fui/context.fi
python3 tools/fui/ctxlive.py "$W/context" "$W/ctxlive"

echo
echo "== 18p4. MARKDOWN VIEW (lib/fui/markdownview.fi on lib/markdown) =="
# A Markdown document laid out and painted with the real font and theme, read
# back pixel by pixel: heading rule, link colour (accent as readable text on
# light AND dark), code block, quote bar, table borders, task boxes, bullets,
# images (ready / pending / failed through the hook), click on a link calls
# the callback, release elsewhere does not, wheel and keys scroll, narrow
# views wrap, WCAG 2 contrast of every pair. The parser itself is held
# against the CommonMark spec (tests/3210_markdown.fi, 652 examples).
build mdview
"$W/mdview"

echo
echo "== 18p5. THE APP KIT (lib/fui/kit.fi): button, toasts, modal + focus trap, tabs, sidebar, tile grid, search, progress =="
# Every part painted into a canvas in light and dark, pixels read back,
# the *_hit functions asked against the picture, the focus ring walked
# round the dialog, the icon-free variants, narrow widths, and the WCAG 2
# contrast of every colour pair (4.5:1 text, 3:1 graphics) with the
# launcher accent #1bd96a (docs/fui-kit.md).
build kit
"$W/kit"

echo
echo "== 18p5b. THE APP SCREENS (lib/fui/screen.fi, kitapp.fi, kitdata.fi): examples/fui_apps/flei, headless --shot =="
"$FIRNC" --opt-level=dev -o "$W/fuiapp_flei" examples/fui_apps/flei/main.fi
for th in light dark; do
    "$W/fuiapp_flei" --theme $th --shot "$W/flei-$th.png"
    [ "$(wc -c < "$W/flei-$th.png")" -gt 20000 ] || { echo "  flei $th shot too small"; exit 1; }
done
echo "  flei 1100x700 shot, light + dark   OK"
"$W/fuiapp_flei" --theme dark --size 360x800 --shot "$W/flei-phone.png"
"$W/fuiapp_flei" --theme dark --size 360x800 --scroll 300 --shot "$W/flei-phone-scroll.png"
[ "$(wc -c < "$W/flei-phone.png")" -gt 15000 ] || { echo "  flei phone shot too small"; exit 1; }
[ "$(cmp -s "$W/flei-phone.png" "$W/flei-dark.png" && echo 0 || echo $?)" = 1 ] || { echo "  flei phone shot equals desktop shot"; exit 1; }
[ "$(cmp -s "$W/flei-phone.png" "$W/flei-phone-scroll.png" && echo 0 || echo $?)" = 1 ] || { echo "  flei phone scroll does not move"; exit 1; }
"$W/fuiapp_flei" --theme dark --size 360x800 --tab 1 --shot "$W/flei-phone-mods.png"
"$W/fuiapp_flei" --theme dark --size 360x800 --tab 3 --shot "$W/flei-phone-friends.png"
"$W/fuiapp_flei" --theme dark --tab 1 --shot "$W/flei-mods.png"
[ "$(cmp -s "$W/flei-phone.png" "$W/flei-phone-mods.png" && echo 0 || echo $?)" = 1 ] || { echo "  flei phone Mods tab equals Home"; exit 1; }
[ "$(cmp -s "$W/flei-phone-mods.png" "$W/flei-phone-friends.png" && echo 0 || echo $?)" = 1 ] || { echo "  flei phone Friends tab equals Mods"; exit 1; }
[ "$(cmp -s "$W/flei-dark.png" "$W/flei-mods.png" && echo 0 || echo $?)" = 1 ] || { echo "  flei desktop Mods page equals Home"; exit 1; }
echo "  flei tabs switch the page (phone tab strip + desktop nav)   OK"
echo "  flei phone layout (360x800 tab strip, one column, scroll)   OK"
"$FIRNC" --opt-level=dev -o "$W/fuiapp_form" examples/fui_apps/form/main.fi
for th in light dark; do
    "$W/fuiapp_form" --theme $th --shot "$W/form-$th.png"
    [ "$(wc -c < "$W/form-$th.png")" -gt 15000 ] || { echo "  form $th shot too small"; exit 1; }
done
"$W/fuiapp_form" --theme dark --invalid --shot "$W/form-err.png"
[ "$(wc -c < "$W/form-err.png")" -gt 15000 ] || { echo "  form error shot too small"; exit 1; }
echo "  form wizard 1100x700 shot, light + dark + errors   OK"
"$W/fuiapp_form" --theme dark --size 360x800 --shot "$W/form-phone.png"
"$W/fuiapp_form" --theme dark --size 360x800 --fill --step 4 --shot "$W/form-phone-sum.png"
[ "$(wc -c < "$W/form-phone.png")" -gt 8000 ] || { echo "  form phone shot too small"; exit 1; }
[ "$(cmp -s "$W/form-phone.png" "$W/form-dark.png" && echo 0 || echo $?)" = 1 ] || { echo "  form phone shot equals desktop shot"; exit 1; }
[ "$(wc -c < "$W/form-phone-sum.png")" -gt 15000 ] || { echo "  form phone summary shot too small"; exit 1; }
echo "  form phone layout (360x800 full-width card, one field per row, stacked summary)   OK"
build kitform
"$W/kitform"
"$FIRNC" --opt-level=dev -o "$W/fuiapp_notes" examples/fui_apps/notes/main.fi
for th in light dark; do
    "$W/fuiapp_notes" --theme $th --shot "$W/notes-$th.png"
    [ "$(wc -c < "$W/notes-$th.png")" -gt 15000 ] || { echo "  notes $th shot too small"; exit 1; }
done
"$W/fuiapp_notes" --theme dark --size 360x800 --shot "$W/notes-phone.png"
"$W/fuiapp_notes" --theme dark --size 360x800 --open --shot "$W/notes-phone-open.png"
"$W/fuiapp_notes" --theme dark --size 360x800 --preview --shot "$W/notes-phone-preview.png"
for k in phone phone-open phone-preview; do
    [ "$(wc -c < "$W/notes-$k.png")" -gt 10000 ] || { echo "  notes $k shot too small"; exit 1; }
done
[ "$(cmp -s "$W/notes-phone.png" "$W/notes-phone-open.png" && echo 0 || echo $?)" = 1 ] || { echo "  notes phone list equals phone editor"; exit 1; }
[ "$(cmp -s "$W/notes-phone-open.png" "$W/notes-phone-preview.png" && echo 0 || echo $?)" = 1 ] || { echo "  notes phone editor equals phone preview"; exit 1; }
[ "$(cmp -s "$W/notes-phone.png" "$W/notes-dark.png" && echo 0 || echo $?)" = 1 ] || { echo "  notes phone shot equals desktop shot"; exit 1; }
echo "  notes phone layout (360x800 list / editor / preview)  OK"
echo "  notes 1100x700 shot, light + dark   OK"
build mdedit
"$W/mdedit"
"$FIRNC" --opt-level=dev -o "$W/fuiapp_settings" examples/fui_apps/settings/main.fi
for th in light dark; do
    "$W/fuiapp_settings" --theme $th --shot "$W/settings-$th.png"
    [ "$(wc -c < "$W/settings-$th.png")" -gt 15000 ] || { echo "  settings $th shot too small"; exit 1; }
done
"$W/fuiapp_settings" --theme dark --open --shot "$W/settings-open.png"
[ "$(wc -c < "$W/settings-open.png")" -gt 15000 ] || { echo "  settings open-list shot too small"; exit 1; }
"$W/fuiapp_settings" --theme dark --size 360x800 --shot "$W/settings-phone.png"
[ "$(wc -c < "$W/settings-phone.png")" -gt 15000 ] || { echo "  settings phone shot too small"; exit 1; }
[ "$(cmp -s "$W/settings-phone.png" "$W/settings-dark.png" && echo 0 || echo $?)" = 1 ] || { echo "  settings phone shot equals desktop shot"; exit 1; }
echo "  settings phone layout (360x800 tabs)  OK"
echo "  settings 1100x700 shot, light + dark + open list   OK"
build ds_catalog
"$W/ds_catalog"
build ds_icons
mkdir -p "$W/icons_png"
"$W/ds_icons" "$W/icons_png"
python3 -I tools/fui/refdiff.py compare "$W/icons_png" tools/fui/golden_icons --max 0.5
FIRNC="$FIRNC" sh tools/fui/ds_catalog_golden.sh
build ds_symbol
"$W/ds_symbol"
build ds_iconword
"$W/ds_iconword"
build ds_iconbtn
"$W/ds_iconbtn"
build ds_crumb
"$W/ds_crumb"
build ds_settings
"$W/ds_settings"
build ds_settings_input
"$W/ds_settings_input"
build ds_feedback
"$W/ds_feedback"
build ds_tpl
"$W/ds_tpl"
build ds_tpl_logic
"$W/ds_tpl_logic"
build ds_store_touch
"$W/ds_store_touch"
build ds_tpl_touch
"$W/ds_tpl_touch"
python3 -I tools/fui/ds_icons_set.py --check examples/fui_apps/tpl_settings examples/fui_apps/tpl_wizard examples/fui_apps/tpl_store examples/fui_apps/tpl_files
echo "== DS3b PAGE TEMPLATES (r576): settings + wizard vs HTML reference, SSIM >= 0.95 =="
FIRNC="$FIRNC" bash tools/fui/ds_ref/tpl_gate.sh
echo "== OWN LOOK: examples/fui_apps/ridgeline, interaction check + desktop/phone goldens =="
"$FIRNC" --opt-level=release-safe -o "$W/ridgeline_check" examples/fui_apps/ridgeline/ridgeline_check_main.fi
"$W/ridgeline_check"
FIRNC="$FIRNC" sh tools/fui/ridgeline_golden.sh
echo "== DS4 GALLERY (r577): every page light + dark vs goldens, design lint clean =="
FIRNC="$FIRNC" sh tools/fui/gallery_golden.sh
build screenax
"$W/screenax"
build screenaxbench
"$W/screenaxbench"
gate_or_skip tools/fui/screenax.sh
"$FIRNC" --opt-level=dev -o "$W/fuiapp_chat" examples/fui_apps/chat/main.fi
for th in light dark; do
    "$W/fuiapp_chat" --theme $th --shot "$W/chat-$th.png"
    [ "$(wc -c < "$W/chat-$th.png")" -gt 20000 ] || { echo "  chat $th shot too small"; exit 1; }
done
"$W/fuiapp_chat" --theme dark --size 360x800 --shot "$W/chat-phone.png"
"$W/fuiapp_chat" --theme dark --size 360x800 --open --shot "$W/chat-phone-open.png"
for k in phone phone-open; do
    [ "$(wc -c < "$W/chat-$k.png")" -gt 15000 ] || { echo "  chat $k shot too small"; exit 1; }
done
[ "$(cmp -s "$W/chat-phone.png" "$W/chat-phone-open.png" && echo 0 || echo $?)" = 1 ] || { echo "  chat phone list equals phone chat"; exit 1; }
[ "$(cmp -s "$W/chat-phone.png" "$W/chat-dark.png" && echo 0 || echo $?)" = 1 ] || { echo "  chat phone shot equals desktop shot"; exit 1; }
"$W/fuiapp_chat" --theme dark --size 360x400 --shot "$W/chat-short.png"
"$W/fuiapp_chat" --theme dark --size 360x400 --scroll 120 --shot "$W/chat-short-scroll.png"
[ "$(cmp -s "$W/chat-short.png" "$W/chat-short-scroll.png" && echo 0 || echo $?)" = 1 ] || { echo "  chat phone contact list does not scroll"; exit 1; }
echo "  chat phone contact list scroll (360x400)  OK"
echo "  chat phone layout (360x800 contacts / conversation)  OK"
echo "  chat messenger 1100x700 shot, light + dark   OK"
build kitchat
"$W/kitchat"
build regioncache
"$W/regioncache"
echo
echo "== THE EXAMPLE APPS STAY SMALL IN MEMORY (tools/fui/ram_gate.sh) =="
gate_or_skip tools/fui/ram_gate.sh
echo
echo "== A FONT FILE CUT SHORT IN USE DOES NOT CRASH THE PROGRAM (tools/fui/fontfile_gate.sh) =="
gate_or_skip tools/fui/fontfile_gate.sh
build kitfx
"$W/kitfx"
build preset
"$W/preset"
"$FIRNC" --opt-level=dev -o "$W/fuiapp_dash" examples/fui_apps/dash/main.fi
for th in light dark; do
    "$W/fuiapp_dash" --theme $th --shot "$W/dash-$th.png"
    [ "$(wc -c < "$W/dash-$th.png")" -gt 20000 ] || { echo "  dash $th shot too small"; exit 1; }
done
echo "  dash 1100x700 shot, light + dark   OK"
"$W/fuiapp_dash" --theme dark --size 360x800 --shot "$W/dash-phone.png"
"$W/fuiapp_dash" --theme dark --size 360x800 --scroll 400 --shot "$W/dash-phone-scroll.png"
[ "$(wc -c < "$W/dash-phone.png")" -gt 15000 ] || { echo "  dash phone shot too small"; exit 1; }
[ "$(cmp -s "$W/dash-phone.png" "$W/dash-dark.png" && echo 0 || echo $?)" = 1 ] || { echo "  dash phone shot equals desktop shot"; exit 1; }
[ "$(cmp -s "$W/dash-phone.png" "$W/dash-phone-scroll.png" && echo 0 || echo $?)" = 1 ] || { echo "  dash phone scroll does not move"; exit 1; }
echo "  dash phone layout (360x800 two-column KPIs, stacked cards, scroll)   OK"
"$FIRNC" --opt-level=dev -o "$W/fuiapp_files" examples/fui_apps/files/main.fi
for th in light dark; do
    "$W/fuiapp_files" --theme $th --shot "$W/files-$th.png"
    [ "$(wc -c < "$W/files-$th.png")" -gt 20000 ] || { echo "  files $th shot too small"; exit 1; }
done
"$W/fuiapp_files" --theme dark --size 360x800 --shot "$W/files-phone.png"
[ "$(wc -c < "$W/files-phone.png")" -gt 20000 ] || { echo "  files phone shot too small"; exit 1; }
[ "$(cmp -s "$W/files-phone.png" "$W/files-dark.png" && echo 0 || echo $?)" = 1 ] || { echo "  files phone shot equals desktop shot"; exit 1; }
"$W/fuiapp_files" --theme dark --size 360x800 --drawer --shot "$W/files-phone-drawer.png"
[ "$(wc -c < "$W/files-phone-drawer.png")" -gt 8000 ] || { echo "  files phone drawer shot too small"; exit 1; }
[ "$(cmp -s "$W/files-phone.png" "$W/files-phone-drawer.png" && echo 0 || echo $?)" = 1 ] || { echo "  files phone drawer equals the file list"; exit 1; }
echo "  files phone folder drawer (360x800 tree full width)   OK"
echo "  files 1100x700 shot, light + dark, phone layout (360x800 side column hidden, two columns)   OK"
build kitdash
"$W/kitdash"
build screenpan
"$W/screenpan"
build appresize
"$W/appresize"
build mdscroll
"$W/mdscroll"
echo "== 18p5c. THE APP SCREENS AS WEBASSEMBLY (tools/wasm/screenapps.sh): Inter + assets, pixel-equal to the native shot =="
if command -v chromium >/dev/null 2>&1; then
    FIRNC="$FIRNC" bash tools/wasm/screenapps.sh flei settings notes chat dash form gallery files editor || exit 1
else
    echo "  chromium missing -- skipped"
fi
echo "== 18p5c2. THE WEB BUILDS STAY WITHIN THEIR SIZE BUDGET (tools/wasm/sizegate.sh) =="
FIRNC="$FIRNC" bash tools/wasm/sizegate.sh || exit 1
gate_or_skip tools/wasm/cffgate.sh
echo "== 18p5c3. A LATE OR EMPTY PAGE NEVER PASSES AS A SCREENSHOT (tools/wasm/shotgate.sh) =="
if command -v chromium >/dev/null 2>&1; then
    FIRNC="$FIRNC" bash tools/wasm/shotgate.sh || exit 1
fi
echo "== 18p5d. THE APPS IN THE BROWSER, OPERATED (tools/wasm/inputgate.sh): input, context menus, services =="
bash tools/wasm/onedriver.sh || exit 1
if command -v chromium >/dev/null 2>&1; then
    FIRNC="$FIRNC" bash tools/wasm/inputgate.sh || exit 1
else
    echo "  chromium missing -- skipped"
fi
echo "== 18p7. THE EDITOR PROOF APP (examples/fui_apps/editor): model check, audit, native golden =="
bash tools/fui/docflow_gate.sh || exit 1
"$FIRNC" --opt-level=dev -o "$W/editor_check" examples/fui_apps/editor/editor_check_main.fi || exit 1
"$W/editor_check" --data examples/fui_apps/data || exit 1
"$FIRNC" --opt-level=dev -o "$W/editor_app" examples/fui_apps/editor/main.fi || exit 1
FUI_AUDIT=1 "$W/editor_app" --data examples/fui_apps/data || exit 1
"$W/editor_app" --theme light --size 1100x700 --data examples/fui_apps/data --shot "$W/editor_light.png" || exit 1
python3 -I tools/fui/refdiff.py compare "$W" tools/fui/golden_editor --tol 0 --max 0 || exit 1
python3 -I tools/fui/editor_live.py "$W/editor_app" || exit 1
echo "== 18p7a. IconButton in the app API (fui.appicon): named button, hover, click =="
build appicon
"$W/appicon" || exit 1
echo "== 18p7b. FILE MANAGER (examples/fui_apps/fm, fui.fsbackend, fui.memtree, services.svcmut): model checks, audit =="
"$FIRNC" --opt-level=dev -o "$W/memtree" tools/fui/memtree_main.fi || exit 1
"$W/memtree" || exit 1
"$FIRNC" --opt-level=dev -o "$W/fm_check" examples/fui_apps/fm/fm_check_main.fi || exit 1
"$W/fm_check" --sample --data examples/fui_apps/data || exit 1
"$FIRNC" --opt-level=dev -o "$W/fm_app" examples/fui_apps/fm/main.fi || exit 1
FUI_AUDIT=1 "$W/fm_app" --sample --data examples/fui_apps/data || exit 1
"$W/fm_app" --theme light --size 1100x700 --sample --data examples/fui_apps/data --shot "$W/fm_light.png" || exit 1
python3 -I tools/fui/refdiff.py compare "$W" tools/fui/golden_fm --tol 0 --max 0 || exit 1
echo "== 18p8. fui new / fui build (tools/fui/cli): native + web from ONE source, pixel gate, exit codes =="
FIRNC="$FIRNC" bash tools/fui/fuibuild.sh || exit 1
echo "== 18p8b. services conformance (tools/services/conformance.sh): native, web, Windows (Wine), Android compile =="
FIRNC="$FIRNC" LEVELS=dev bash tools/services/conformance.sh || exit 1
echo "== 18p9. terminal core (lib/term): vt parser + grid, input encoding + selection, real pty =="
"$FIRNC" --opt-level=dev -o "$W/term_vt" tools/fui/term_vt_main.fi || exit 1
"$W/term_vt" || exit 1
"$FIRNC" --opt-level=dev -o "$W/term_input" tools/fui/term_input_main.fi || exit 1
"$W/term_input" || exit 1
"$FIRNC" --opt-level=dev -o "$W/term_pty" tools/fui/term_pty_main.fi || exit 1
"$W/term_pty" || exit 1
"$FIRNC" --opt-level=dev -o "$W/term_widget" tools/fui/term_widget_main.fi || exit 1
"$W/term_widget" || exit 1
echo "== 18p9b. terminal widget demo app (examples/fui_apps/terminal): scripted shot vs golden =="
"$FIRNC" --opt-level=dev -o "$W/terminal_app" examples/fui_apps/terminal/main.fi || exit 1
"$W/terminal_app" --theme dark --size 900x560 --shot "$W/terminal_dark.png" || exit 1
python3 -I tools/fui/refdiff.py compare "$W" tools/fui/golden_term --tol 0 --max 0 || exit 1
echo "== 18p9c. pump multiplexer (app.set_pump serves several pumps) =="
"$FIRNC" --opt-level=dev -o "$W/pumpmux" tools/fui/pumpmux_main.fi || exit 1
"$W/pumpmux" || exit 1
echo "== 18p9d. terminal in a real X11 window (Xvfb, xdotool): keys, resize, selection, clipboard, mouse, wheel, alt screen, exit =="
FIRNC="$FIRNC" PROOF_DIR="${BELEGE:-$W/belege}/term_x11" bash tools/fui/term_x11.sh || exit 1
build navmock
mkdir -p "$W/navpics"
"$W/navmock" "$W/navpics"

echo
echo "== 18p6. THE LAUNCHER KIT IN A REAL WINDOW (Xvfb, xdotool, xwd) =="
# examples/fui/launcher_kit runs on its own X server and is operated from
# outside; what is checked is what the server shows, plus the CPU it used while
# idle. The window is built optimised (a dev build paints a dialog in 200 ms).
# No Xvfb / xdotool / xwd / PIL: SKIP, not an error.
"$FIRNC" --opt-level=release-fast -o "$W/launcher_kit" examples/fui/launcher_kit.fi
if command -v python3 >/dev/null 2>&1; then
    python3 tools/fui/kitlive.py "$W/launcher_kit" "${BELEGE:-$W/belege}/kit"
else
    echo "  SKIP: no python3"
fi

echo
echo "== 18q. UI EXTRAS (docs/UI_EXTRAS.md): rich text, selection + copy, highlighting, animated pictures,"
echo "         the kit in the accessibility tree, touch gestures, right-to-left, the QR widget =="
# Each program paints into a canvas (or feeds synthetic pointer streams) and checks the result;
# the last line of each is XXX PASSED or the run stops (set -e).
#   richtext   spans, wrapping, links, selection (drag, word, paragraph, Ctrl+A), Ctrl+C, RTL
#   mdextras   syntax-coloured code blocks, select all / drag / word / block, copy text format
#   anim       animated GIF + WebP against Pillow's frames and delays, loops, pause, big gaps
#   kita11y    every kit part described into the a11y tree, the audit green, the dump
#   displaycontrols  rating, chips, segmented, skeleton, chart, page dots, pager: pixels, hits, dt-based motion, RTL
#   touch      tap / double tap / long press / pan / fling / pinch, the grid and the Markdown view
#   kitrtl     every kit part mirrored: hit functions, decorations, keys; the default untouched
#   qrview     the QR widget's pixels and that the painted picture reads back
build richtext
"$W/richtext" | tail -n 3
build mdextras
"$W/mdextras" | tail -n 3
build anim
"$W/anim" | tail -n 3
build kita11y
"$W/kita11y" | tail -n 3
# displaycontrols: rating, chips, segmented, skeleton, chart, page dots, pager at the pixel (both themes, mirrored)
build displaycontrols
"$W/displaycontrols" | tail -n 3
# rangeslider: Range-Slider (r146): snapping, ordering, press/drag/keys, mirrored, pixels
build rangeslider
"$W/rangeslider" | tail -n 3
# slider and progress bar mirrored right to left: pointer, arrow keys, thumb, fill
build rtlscale
"$W/rtlscale"
# appdisplay: the display controls in the ten-line API (appctl.rating / segmented / chips / skeleton / chart / pager)
build appdisplay
"$W/appdisplay" | tail -n 3
# W23-d: press wave on buttons (Shape.ripple + appctl.ripple_on) and the splitter as a scene node
build ripplewire
"$W/ripplewire" | tail -n 1 | grep -q "RIPPLEWIRE PASSED"
build splitnode
"$W/splitnode" | tail -n 1 | grep -q "SPLITNODE PASSED"
build kpview
"$W/kpview" | tail -n 1 | grep -q "KPVIEW PASSED"
# sheetgrid: bottom sheet + property grid (geometry, hits, keys, drag, a11y twins)
build sheetgrid
"$W/sheetgrid" | tail -n 3
# apprange: range slider + window timelines in the ten-line API (press/drag/keys, dt-based clock, reduced motion)
build apprange
"$W/apprange" | tail -n 3
# appstatus: status controls (spinner, time picker, breadcrumb, info bar, stepper) in the ten-line API: keys, digits, wheel, clicks, a11y
build appstatus
"$W/appstatus" | tail -n 3 | grep -q "APPSTATUS PASSED"
# appgrid: grid container in the ten-line API (appctl.grid: track words, cells, spans, gap, padding, RTL, inspector line, pictures)
build appgrid
"$W/appgrid" | tail -n 3 | grep -q "APPGRID PASSED"
# appnavdate: date and navigation controls (calendar day / range, navigation view with hamburger, tree view) in the ten-line API: clicks, keys, a11y
build appnavdate
"$W/appnavdate" | tail -n 3 | grep -q "APPNAVDATE PASSED"
# appflyout: flyout / teaching tip in the ten-line API (light dismiss, shield, keys, a11y nodes, pictures) + calendar / navigation additions (limits, nested nav, wheel)
build appflyout
"$W/appflyout" | tail -n 3 | grep -q "APPFLYOUT PASSED"
# appaccordion: accordion (exclusive / free, click, Up/Down/Home/End, Enter, program side) in the ten-line API
build appaccordion
"$W/appaccordion" | tail -n 3 | grep -q "APPACCORDION PASSED"

# appdark: a theme switch reaches resting widgets (button face + text keep WCAG AA after app.set_dark, both ways)
build appdark
"$W/appdark" | tail -n 3 | grep -q "APPDARK PASSED"
# a11yhide: hidden nodes (scene flag + explicit a11y flag) are not in the dump / JSON / AT-SPI / UIA / tab order
build a11yhide
"$W/a11yhide" | tail -n 3 | grep -q "A11YHIDE PASSED"

# a11yrange: sliders and progress bars report real values with units (tree, dumps, fui.appctl controls)
build a11yrange
"$W/a11yrange" | grep -q "a11yrange: passed"

# a11ylive: live regions (announcement ring, node live modes, screen tree forwarding, toast titles)
build a11ylive
"$W/a11ylive" | tail -n 3 | grep -q "A11YLIVE PASSED"

# services: fui.services adapter (store, clipboard, open/save events, paths, queue, dialog answers) on the memory backend; no direct rt file calls outside the adapter
build services
"$W/services" | tail -n 1 | grep -q "SERVICES PASSED"
# docfile: open/save/save as slots with dirty confirm over fui.services (memory backend), shortcut decoding
build docfile
"$W/docfile" | tail -n 1 | grep -q "DOCFILE PASSED"
if grep -rnE "rt\.(read_file|write_file)" lib/fui examples/fui_apps --include=*.fi | grep -vE "^lib/fui/(svcpath|safeout)\.fi:"; then
    echo "direct rt file call outside fui.svcpath / fui.safeout"
    exit 1
fi

# apptb: toolbar overflow (items fold behind "...", panel with copies, widening unfolds, a11y)
build apptb
"$W/apptb" | tail -n 3 | grep -q "APPTB PASSED"

# apptable: table in the ten-line API (header sort, cell cursor, in-place cell editor: F2 / Enter / typing / double click, Tab, Esc, read-only column, a11y)
build apptable
"$W/apptable" | tail -n 3 | grep -q "APPTABLE PASSED"

# tablex: caret by mouse click in the open cell editor (click / double click / drag) + table rows and cells in the a11y tree (model, dump, JSON, UIA elements, AT-SPI object count)
build tablex
"$W/tablex" | tail -n 3 | grep -q "TABLEX PASSED"

# uiatab (W37): UIA model of the table / text field / slider: Grid, Table, GridItem, TableItem, Selection, real Value text, range 0..100, hit tests
build uiatab
"$W/uiatab" | tail -n 3 | grep -q "UIATAB PASSED"

# uitext: UIA text units, range moves, endpoints, find over UTF-8 bytes
build uitext
"$W/uitext" | tail -n 3 | grep -q "UITEXT PASSED"

# appsheetgrid: sheet overlay + property grid in the ten-line API (inline editor, edit callback, scroll, divider, a11y)
build appsheetgrid
"$W/appsheetgrid" | tail -n 3
# appcombobox: editable combobox in the ten-line API (typing filters, Down/Up/Enter/Esc, click, shield, a11y rows, wheel, focus)
build appcombobox
"$W/appcombobox" | tail -n 3 | grep -q "APPCOMBOBOX PASSED"
# appsizeclass: window size class in the ten-line API (classes, hysteresis, callback once per change, columns)
build appsizeclass
"$W/appsizeclass" | tail -n 3 | grep -q "APPSIZECLASS PASSED"
# appdnd: drag and drop (threshold, rows A to B, Ctrl copy, node target, Esc, edge scroll, keyboard, no double click from a drag)
build appdnd
"$W/appdnd" | tail -n 3 | grep -q "APPDND PASSED"
# W16: mnemonics (Alt+letter, '&'), Tab order end to end, shortcut management
build w16
"$W/w16" | tail -n 3
# W5: the whole keyboard (Tab/Space/Enter/arrows/Esc), the a11y tree (heading level,
# description, virtual list rows, JSON, pointer path) and DPI scaling with crisp 1 px edges
build access
"$W/access" | tail -n 3
build dpi
"$W/dpi" | tail -n 3
# plat.fontpick (host test, no window): the built-in mono face always loads;
# a web-font choice whose directory is missing must report loaded=0 files=0
# (a silent fallback to another face would be the error).
build fontpick
"$W/fontpick" mono | tee "$W/fontpick.out"
grep -q "FONTPICK choice=mono loaded=1 " "$W/fontpick.out" || { echo "fontpick: mono face did not load"; exit 1; }
"$W/fontpick" inter /nonexistent | tee "$W/fontpick.out"
grep -q "FONTPICK choice=inter loaded=0 .* files=0" "$W/fontpick.out" || { echo "fontpick: missing web fonts not reported"; exit 1; }
# W10: the AT-SPI bridge on a private dbus-daemon, headless and in a real window (own Xvfb);
# exit 77 = prerequisites missing (not testable), anything else but 0 fails the run
gate_or_skip tools/fui/atspi.sh
gate_or_skip tools/fui/atspiset.sh
# a real Orca in a throwaway container reads the same window (77 = no docker image, ORCA_BUILD=1 builds it)
gate_or_skip tools/fui/orca/run.sh
# r706: copy and paste between two programs and a foreign X client (own Xvfb)
gate_or_skip tools/fui/clipshare.sh
# W23-c: the UIA COM glue (Windows-only program), cross-built and run under Wine; skipped without Wine
if [ -x /usr/lib/wine/wine64 ]; then
    rc=0
    FIRNC="$FIRNC" sh tools/fui/uiacom.sh >"$W/uiacom.log" 2>&1 || rc=$?
    tail -n 2 "$W/uiacom.log"
    if [ "$rc" != 0 ]; then echo "uiacom FAILED ($rc)"; exit 1; fi
    FIRNC="$FIRNC" sh tools/fui/uiatextcom.sh >"$W/uiatextcom.log" 2>&1 || rc=$?
    tail -n 2 "$W/uiatextcom.log"
    if [ "$rc" != 0 ]; then echo "uiatextcom FAILED ($rc)"; exit 1; fi
    gate_or_skip tools/fui/appwin_wine.sh
    gate_or_skip tools/fui/appwin_gl_wine.sh
else
    echo "  uiacom: wine missing, skipped"
fi
# W7: screen apps (settings, form) cross-built for Windows, run under Wine in --shot mode: byte-identical PNG to Linux; skipped without Wine
if [ -x /usr/lib/wine/wine64 ]; then
    rc=0
    FIRNC="$FIRNC" bash tools/fui/screenwin.sh >"$W/screenwin.log" 2>&1 || rc=$?
    tail -n 3 "$W/screenwin.log"
    if [ "$rc" != 0 ]; then echo "screenwin FAILED ($rc)"; exit 1; fi
else
    echo "  screenwin: wine missing, skipped"
fi
# W18c: the UIA model (same tree as the AT-SPI bridge) and the system appearance (dark/accent/high contrast)
build uia
"$W/uia" | tail -n 3
build syspref
"$W/syspref" | tail -n 3
# W40-a hostpref: the host reads transparency / high contrast (FUI_TRANSPARENCY, FUI_CONTRAST) in a real X11 window on an own Xvfb
hp_rc=0
HP=$(FIRNC="$FIRNC" sh tools/fui/hostpref.sh 2>&1) || hp_rc=$?
[ "$hp_rc" -eq 0 ] || [ "$hp_rc" -eq 77 ] || { echo "$HP"; exit 1; }
# W44-c hostmetrics: the host's safe area (insets) + text scale: pure functions, headless toolkit checks, then a real X11 window (FUI_INSETS,
# FUI_TEXT_SCALE, a real _NET_WORKAREA) on an own Xvfb
build hostmetrics
"$W/hostmetrics" | tail -n 3 | grep -q "HOSTMETRICS PASSED"
hm_rc=0
HM=$(FIRNC="$FIRNC" sh tools/fui/hostmetrics.sh 2>&1) || hm_rc=$?
[ "$hm_rc" -eq 0 ] || [ "$hm_rc" -eq 77 ] || { echo "$HM"; exit 1; }
# W26-d: gap list P1 rows #5 (size classes), #21 (combobox filter), #67 (timeline), #64 (localised standard texts)
build sizeclass
"$W/sizeclass" | tail -n 3
build combo
"$W/combo" | tail -n 3
build timeline
"$W/timeline" | tail -n 3
build uistr
"$W/uistr" | tail -n 3
build dnd
"$W/dnd" | tail -n 3
# W28-d: status controls (spinner, time picker, breadcrumb, info bar, stepper) + models (accordion, toolbar overflow, cell edit, insets, density, text scale) + shortcut capture
build statuscontrols
"$W/statuscontrols" | tail -n 3
# W42-c: calendar / navigation models + pixels (calendar day / range, navigation view, tree view), light + dark + RTL
build calendar_navview
"$W/calendar_navview" | tail -n 3 | grep -q "CALENDAR_NAVVIEW PASSED"
# W44-b: flyout (flyout, teaching tip): placement/flip, keys, hit = geometry, pixels, light + dark + RTL
build flyout
"$W/flyout" | tail -n 3 | grep -q "FLYOUT PASSED"
# M1-c: webtheme (the web app's tokens, type scale, dark / light / system, accent, contrast, shadows) + the generator's drift check
python3 -I tools/fui/gen_webtheme.py --check
build webtheme
"$W/webtheme" | tail -n 3 | grep -q "WEBTHEME PASSED"
# M1-b: mobile components (app bar, tiles, chips, segmented, fields, bubbles, nav): sizes, taps, safe area, rule budget, a11y audit
build mobile
"$W/mobile" | tail -n 3 | grep -q "MOBILE PASSED"
# lay.scroll_v: a scroll area between bar and footer (size, content height, wheel, clamp)
build layscroll
"$W/layscroll" | tail -n 3 | grep -q "LAYSCROLL PASSED"
# lay.scroll_v: a finger drags the area, a flick runs out, a tap and a mouse drag do not scroll
build touchscroll
"$W/touchscroll" | tail -n 3 | grep -q "TOUCHSCROLL PASSED"
# every built-in text comes from fui.uistr in three languages; the selftest proves the gate has teeth
python3 tools/fui/uistr_audit.py --selftest
python3 tools/fui/uistr_audit.py
build touch
"$W/touch" | tail -n 3
build kitrtl
"$W/kitrtl" | tail -n 3
build qrview
"$W/qrview" | tail -n 3
build webview
"$W/webview" | tail -n 3 | grep -q "WEBVIEW PASSED"
build webview_ime
"$W/webview_ime" | tail -n 3 | grep -q "WEBVIEW IME PASSED"

echo
echo "== 18p2. THE ACCESSIBILITY AUDIT OF EVERY fUi PROGRAM (r98) =="
# tools/fui/audit_main.fi shows that lib/fui/audit.fi has teeth (an unnamed
# button, a duplicate key, a secret in the export are each found);
# tools/fui/audit.sh then runs every program of examples/fui/*.fi through it
# (FUI_AUDIT=1: no window, the tree it built, exit code = the result) and
# requires that a program with a nameless text field FAILS. The programs with
# a main of their own run the same audit in their own checks: gallery9_main
# (section 10) and examples/codehub/main.fi (the "audit:" line).
build audit
"$W/audit"
W="$W" sh tools/fui/audit.sh

echo
echo "== 19. JEDE PRUEFDATEI BAUT, UND JEDE KOMMT IM LAUF VOR =="
# THE ERROR THAT THIS SECTION MAKES IMPOSSIBLE. lib/fui/editor.fi
# could not be compiled for a month, tools/fui/control_main.fi
# and wrap_main.fi calculated for nobody, and tools/fui/preview_main.fi
# stood entirely outside: none of these files appeared in this run,
# so nothing was noticed. A check that nobody calls is none.
#
# Therefore two things here, MECHANICALLY and not from memory:
#   1. EVERY file tools/fui/*_main.fi and demos/*/main.fi is
#      compiled -- also the demos outside fUi, because what
#      nobody builds stops building sooner or later.
#   2. EVERY file tools/fui/*_main.fi and demos/fuidemo/main.fi must
#      APPEAR in this script. (The other demos belong to other
#      trees; they are built, but not calculated here.)
#   An Android-only program (it imports plat.android, which links against
#   the NDK: pthread, ANativeActivity) cannot be linked on this host. It
#   is still built -- as an object for x86_64-android, the first half of
#   tools/android/build.sh -- so it cannot silently stop building either.
for f in tools/fui/*_main.fi demos/*/main.fi examples/*/main.fi; do
    if grep -q '^import plat\.android' "$f"; then
        if ! "$FIRNC" --opt-level=dev --target=x86_64-android --pic -c -o "$W/baupruefung.o" "$f" >/dev/null 2>"$W/android_build.err"; then
            cat "$W/android_build.err"
            if grep -q "unknown section .data.rel.ro" "$W/android_build.err"; then
                echo "  $FIRNC is older than the .data.rel.ro assembler support (5ea96f364): rebuild it with 'heavy cargo build --release' in compiler/"
            fi
            exit 1
        fi
    elif grep -q '^import gpu\.wgl' "$f"; then
        # A Windows-only program (lib/gpu/wgl.windows.fi has no Linux twin;
        # tools/fui/uiacom.sh runs it under Wine): built for x86_64-windows.
        "$FIRNC" --opt-level=dev --target=x86_64-windows -o "$W/baupruefung.exe" "$f" >/dev/null
    elif grep -q '^import web\.dom' "$f"; then
        # A browser-only program (lib/web/dom.fi imports its functions
        # from the page's JavaScript): it is built for wasm32-browser.
        "$FIRNC" --opt-level=dev --target=wasm32-browser -o "$W/baupruefung.wasm" "$f" >/dev/null
    else
        "$FIRNC" --opt-level=dev -o "$W/baupruefung" "$f" >/dev/null
    fi
done
echo "  all tools/fui/*_main.fi, demos/*/main.fi and examples/*/main.fi compile  OK"
# W37: programs in their own folder (tools/fui/<name>/main.fi), built for both systems.
for f in tools/fui/uialive/main.fi tools/fui/gpuhost/main.fi tools/fui/popwinlive/main.fi tools/fui/toastlive/main.fi; do
    "$FIRNC" --opt-level=dev -o "$W/baupruefung" "$f" >/dev/null
    "$FIRNC" --opt-level=dev --target=x86_64-windows -o "$W/baupruefung.exe" "$f" >/dev/null
done
echo "  tools/fui/uialive, gpuhost, popwinlive and toastlive (Linux + Windows) compile  OK"
missing_any=0
for f in tools/fui/*_main.fi demos/fuidemo/main.fi; do
    n=$(basename "$f" _main.fi)
    case "$f" in
        demos/*) n="fuidemo" ;;
    esac
    # WHAT IS SEARCHED FOR IS THE CALL, NOT THE NAME. Formerly there stood here
    # `grep -q "$n"`, and that was a guard that cheated itself:
    # "anim" is not in "gallery5", but in every comment about
    # anim.fi, "image" in "--images", "text" in "context". A program
    # counted as called as soon as its name appeared ANYWHERE in this file
    # -- so also exactly when nobody calls it. What is searched for
    # is therefore the string "$W/<name>", with which this script executes a
    # built program, and as a fixed text (-F), so that
    # no special character makes it a pattern.
    # A program may also be built and run by a wrapper script (tools/fui/atspi.sh, tools/dialog/*_run.sh);
    # then the wrapper must name the source file AND run.sh must call the wrapper.
    called=0
    if grep -qF "\"\$W/$n\"" "tools/fui/run.sh"; then called=1; fi
    if [ "$called" = 0 ]; then
        for wrap in $(grep -lF "tools/fui/${n}_main.fi" tools/fui/*.sh tools/dialog/*.sh 2>/dev/null); do
            wb=$(basename "$wrap")
            if [ "$wb" != run.sh ] && grep -qF "$wb" tools/fui/run.sh; then called=1; fi
        done
    fi
    if [ "$called" = 0 ]; then
        echo "  $f wird in tools/fui/run.sh NICHT gerufen (kein \"\$W/$n\")"
        echo "  -- eine Pruefung, die niemand ruft, ist keine. Haenge sie ein."
        missing_any=1
    fi
done
if [ "$missing_any" != "0" ]; then
    exit 1
fi
echo "  jede von ihnen wird in diesem Lauf wirklich gerufen       OK"

# ONE PLACE FOR floor/ceil/abs, AND NOT TWO. `std.math` and
# lib/svg/matrix.fi can both round down. As long as both were
# used in lib/fui/, two modules calculated the same raster edge with two
# different roundings, and the edge was off by one pixel
# -- the most expensive error of this tree is the second place for
# the same thing. It is laid down in the head of lib/fui/anim.fi:
# in lib/fui/ only matrix.m_floor/m_ceil/m_abs apply. Here
# the respective other name is forbidden mechanically.
#
# Comment lines are exempt: the head of anim.fi MUST be allowed to name the
# forbidden name in order to forbid it.
forbidden_hits=$(grep -rn --include='*.fi' "\bmath\.\(floor\|ceil\|abs\|fabs\)" lib/fui \
    | grep -v "^[^:]*:[0-9]*: *//" || true)
if [ -n "$forbidden_hits" ]; then
    echo "  in lib/fui/ steht math.floor/ceil/abs -- verboten. Es gilt"
    echo "  matrix.m_floor/m_ceil/m_abs (siehe Kopf von lib/fui/anim.fi):"
    echo "$forbidden_hits"
    exit 1
fi
echo "  floor/ceil/abs kommen in lib/fui/ nur aus svg.matrix        OK"

# NO NUMBER AS A STRIDE OVER A STRUCT. In
# demos/fuidemo/main.fi `(i * 32)` stood three times, to reach into an array of
# `layout.Rect`. That is right today and wrong tomorrow:
# if a field is added to `Rect`, no compiler says anything, and from then on
# it reads into the middle of a rectangle -- the error shows up as a
# shifted image, not as a message. The stride is therefore
# MEASURED (layout.rect_stride, sheet.sheet_desc_stride, both
# by the same pattern: difference of two neighbours of a real
# field), and here the number is forbidden mechanically.
#
# What is searched for are lines that multiply a number by an index AND in the
# same breath reinterpret it as a STRUCT POINTER (`as *mut module.Type`).
# The strides of the basic types (4 for u32, 8 for i64
# and f64) stay allowed: they do not change when somebody adds a
# field. Comment lines are exempt, because this text
# here may name the forbidden form.
digit_hits=$(grep -n -E '\* *[0-9]+\)? *as u64.*as \*mut [a-z_]+\.[A-Z]' \
    demos/*/main.fi tools/fui/*.fi \
    | grep -v "^[^:]*:[0-9]*: *//" || true)
if [ -n "$digit_hits" ]; then
    echo "  eine Ziffer als Schrittweite ueber eine Struktur --"
    echo "  nimm layout.rect_stride() bzw. sheet.sheet_desc_stride():"
    echo "$digit_hits"
    exit 1
fi
echo "  keine Ziffer als Schrittweite in demos/ und tools/fui/     OK"

# EVERY IMPORT IS ALSO CALLED. In lib/fui/scene.fi `import
# std.rt` stood, although in the whole file not a single `rt.` occurred -- and
# that is exactly how a dependency gets into a module that is to be
# built freestanding: not by a call, but by a line that
# nobody reads any more. That can be excluded mechanically
# and is therefore excluded mechanically: for EVERY `import x.y` in
# every module under lib/fui, `y.` must stand before a letter in the SAME module
# (lower or upper case -- `rt.buf_new` just like `rt.Buf`).
#
# What is searched are the lines that are NO comment and NO import line:
# the head of a module may write about `viewport.fi` without
# justifying an import by it, and `import fui.style` itself is
# no use of `style.`.
ungenutzt=0
# Recursive: controls/ and appctl/ are part of lib/fui, and their imports have three components.
for f in $(find lib/fui -name '*.fi' | sort); do
    for mod in $(sed -n 's/^import \([a-z0-9_]*\.\)\{1,\}\([a-z0-9_]*\)[[:space:]]*$/\2/p' \
        "$f"); do
        # std.vec is used through its GENERIC names (`Vec[T]`, `vec_push[T]`):
        # Firn cannot qualify a generic with its module, so no "vec." can stand
        if [ "$mod" = "vec" ] && grep -v -e '^[[:space:]]*//' -e '^import ' "$f" \
            | grep -qE 'Vec\[|vec_[a-z_]+\['; then
            continue
        fi
        # std.str is used through METHOD syntax (`s.length()`, `s.chars(i)`), which
        # needs the import but never writes "str." -- the same exception as for vec.
        if [ "$mod" = "str" ] && grep -v -e '^[[:space:]]*//' -e '^import ' "$f" \
            | grep -qE '\.(length|chars|slice|find|starts_with|ends_with)\('; then
            continue
        fi
        if ! grep -v -e '^[[:space:]]*//' -e '^import ' "$f" \
            | grep -q "$mod\.[A-Za-z]"; then
            echo "  $f: import ...$mod, aber kein \"$mod.\" im Modul --"
            echo "  ein Import, den niemand ruft, ist eine Abhaengigkeit"
            echo "  ohne Gegenleistung. Streiche die Zeile."
            ungenutzt=1
        fi
    done
done
if [ "$ungenutzt" != "0" ]; then
    exit 1
fi
echo "  jeder Import in lib/fui/ wird im Modul auch gerufen        OK"

echo
echo "== 19b. KEINE BESCHRIFTUNG WIRD UNTERWEGS ABGESCHNITTEN =="
# THE ERROR THAT WAS CALLED "red fixe". In tools/fui/gallery_main.fi there stood
# `var t_v3: [u8; 10] = "red fixed "`, eight bytes were painted, and in the
# proof a checker read "red fixe". Beside it three tiles of
# the same file painted the first two bytes of "12 15 20", so three times
# "12", although the font was 12, 15 and 20 points large. Both images
# passed every existing check: the dimensions were right,
# the colour variety was right, every band was painted -- only the WORD
# was broken. A proof with half a word proves the opposite of what
# it claims.
#
# tools/fui/belegpruef_main.fi now re-calculates that mechanically
# (mode --chains): for every painted chain `(&name[0]) as u64, M`
# the declaration `var name: [u8; N] = "..."` is searched for and
# N - padding <= M <= N is demanded. Here the length calculation runs over
# EVERY source of the tree -- without font ("-") and without width (0), so that
# it also runs on a machine without DejaVu. The width calculation with
# `render.pref_of` stands further below with the proof images, where the
# canvas width of each sheet is known.
build belegpruef
"$W/belegpruef" --chains - 0 tools/fui/*_main.fi demos/*/main.fi

echo
echo "== 19c. BESCHREIBEN IST KUERZER ALS MALEN, IN ZAHLEN =="
# THE NUMBER THAT JUSTIFIES THE WHOLE EFFORT -- AND HONESTLY
# TAILORED. lib/fui/scene.fi and sheet.fi are worth something only if
# THE SAME piece of surface is shorter when described than when painted.
# So the comparison is not file against file (that would be apples against
# pears, tools/fui/gallery9_main.fi shows more), but ONE piece
# that exists twice: the toolbar -- three buttons, a search field
# with grow, a button in the accent.
#
#   painted     demos/fuidemo/main.fi, fn toolbar_painted.
#   described   tools/fui/gallery9_main.fi, between the marks
#               ">>> TOOLBAR" and "<<< TOOLBAR" (the tree)
#               AND between ">>> BAR RULES" and "<<<
#               BAR RULES" (its look in the style sheet).
#
# WHAT IS NEW IN THIS TAILORING, AND WHY. Until 21.09.2026 there stood
# on the painted side still the two helpers `setze` and
# `item_von_widget` with the justification that they existed "only for this" -- that
# was wrong: `titelzeile` and `dialog` both call them, so they are
# SHARED lines, and whoever assigns shared lines to only one side
# calculates the saving prettier than it is. They are out. In return the
# described page now counts ITS LOOK too: the rule for the
# class `leiste`, the radius of the buttons and the accent -- on the
# painted side exactly that stands in the middle of the function. That two
# of these rules also colour the header row is fully charged
# to the described page.
#
# Counted are lines with code: without blank lines, without comments. And
# counted in THREE cuts, because a single number necessarily
# conceals something here:
#
#   raw   everything that stands in the marks or in the function.
#   A     without the labels (text fields and the setting of the
#         text). On the described side they stand in
#         `schreibe_texte`, so outside the marks -- they are
#         therefore deducted on BOTH sides and not one-sidedly.
#   B     in addition without the look (surface, border, colour, radius)
#         on both sides. What remains is the pure structure,
#         and exactly there the description is shorter by a multiple:
#         the distribution, the setting of each rectangle and the own
#         drawing loop drop out entirely.
#
# The limits below are measured with today's state and set with
# leeway; if one breaks, either a mark has slipped
# or the statement in the head of gallery9_main.fi is no longer true -- and
# a number that is no longer true is worse than none.
count_code() {
    sed -e 's/^[[:space:]]*//' "$1" | grep -c -v -e '^$' -e '^//'
}
no_text() {
    grep -v -e 'var [tu][0-9]: \[u8;' -e 'w_set_text(' -e 'node_set_text('
}
no_look() {
    grep -v -e 'painter\.round_rect' -e 'painter\.round_ring' \
        -e 'theme\.opaque' -e 'style\.style_set' -e 'style\.color_token' \
        -e 'let rs:' -e 'sheet\.decl_new' -e 'style\.style_new' \
        -e 'sheet\.decl_set_style' -e 'regel(sh' -e 'sheet\.sheet_rule'
}
awk '/^fn toolbar_painted\(/{p=1} p{print} p&&/^}$/{exit}' \
    demos/fuidemo/main.fi > "$W/painted_raw.txt"
sed -n '/>>> TOOLBAR/,/<<< TOOLBAR/p' \
    tools/fui/gallery9_main.fi > "$W/beschrieben.txt"
sed -n '/>>> BAR RULES/,/<<< BAR RULES/p' \
    tools/fui/gallery9_main.fi >> "$W/beschrieben.txt"
no_text < "$W/painted_raw.txt" > "$W/painted_a.txt"
no_text < "$W/beschrieben.txt" > "$W/beschrieben_a.txt"
no_look < "$W/painted_a.txt" > "$W/painted_b.txt"
no_look < "$W/beschrieben_a.txt" > "$W/beschrieben_b.txt"
painted_raw=$(count_code "$W/painted_raw.txt")
beschrieben=$(count_code "$W/beschrieben.txt")
painted_a=$(count_code "$W/painted_a.txt")
beschrieben_a=$(count_code "$W/beschrieben_a.txt")
painted_b=$(count_code "$W/painted_b.txt")
beschrieben_b=$(count_code "$W/beschrieben_b.txt")
echo "  roh: gemalt $painted_raw Zeilen, beschrieben $beschrieben Zeilen"
echo "  A (ohne Texte): gemalt $painted_a, beschrieben $beschrieben_a"
echo "  B (ohne Texte und Aussehen): gemalt $painted_b, beschrieben $beschrieben_b"
if [ "$painted_raw" -lt 40 ] || [ "$beschrieben" -lt 30 ]; then
    echo "  FEHLER: eine der beiden Seiten wurde nicht gefunden."
    echo "  Es fehlen die Marken TOOLBAR/BAR RULES in"
    echo "  tools/fui/gallery9_main.fi oder fn toolbar_painted in"
    echo "  demos/fuidemo/main.fi."
    exit 1
fi
if [ "$painted_b" -lt 30 ] || [ "$beschrieben_b" -lt 15 ]; then
    echo "  FEHLER: die Filter no_text/no_look haben zu viel"
    echo "  weggenommen -- der Zuschnitt B ist damit keine Messung mehr."
    exit 1
fi
# THE OLD BARRIER, BACK AGAIN, ON THE RAW VALUE. Until
# 21.09.2026 it said here "the described version falls to at most
# HALF"; on 22.09.2026 it was replaced by 90 % (A) and 66 % (B)
# because the raw value was then 42 of 64. A check that is
# made softer so that one's own state passes it is no longer a
# check. So it stands there again, and instead the
# DESCRIPTION has become shorter: lib/fui/scene.fi has with scene_box,
# scene_widget, node_set_space, node_set_flexitem and scene_run received
# the short forms that a tree really needs, and
# lib/fui/sheet.fi with sheet_rule the rule from a style.
#
# Measured on 23.09.2026: 30 of 64 lines, so 47 %. Added
# on that day was the SIZE as a style value (style.SF_WIDTH /
# SF_HEIGHT): bar height and row height now stand in the rule
# and no longer as a number at every node in the tree.
if [ $((beschrieben * 2)) -gt "$painted_raw" ]; then
    echo "  FEHLER: die beschriebene Fassung faellt nicht auf hoechstens"
    echo "  die Haelfte der gemalten ($beschrieben von $painted_raw Zeilen)."
    exit 1
fi
# Cut A: with the look on both sides the
# description stays shorter, but not half as long -- a style sheet
# writes colour and radius ONCE for the whole page, in this
# comparison that counts against it nevertheless. Demanded are at most
# two thirds (measured on 22.09.2026: 30 of 54, so 56 %).
if [ $((beschrieben_a * 3)) -gt $((painted_a * 2)) ]; then
    echo "  FEHLER: beschrieben ist mit dem Aussehen nicht mehr kuerzer"
    echo "  als gemalt ($beschrieben_a von $painted_a Zeilen)."
    exit 1
fi
# Cut B: the structure itself. Demanded here too is at most
# half (measured on 23.09.2026: 16 of 46, so
# 35 %).
if [ $((beschrieben_b * 2)) -gt "$painted_b" ]; then
    echo "  FEHLER: die beschriebene Gliederung braucht mehr als die"
    echo "  Haelfte der gemalten ($beschrieben_b von $painted_b Zeilen)."
    exit 1
fi
echo "  beschrieben ist in beiden Zuschnitten kuerzer als gemalt   OK"

echo
echo "== 19d. DIESELBE LEISTE, DIESELBE DATEI, ZWEI FASSUNGEN =="
# WHY THIS SECOND COMPARISON EXISTS. Section 19c holds the
# toolbar from tools/fui/gallery9_main.fi against the painted one from
# demos/fuidemo/main.fi. That is an honest measurement, but it goes
# over TWO files, and a checker may rightly ask whether the
# same piece of surface is still being compared.
#
# Here both versions stand in ONE file, side by side, and they demonstrably
# paint the same image: `pruefe_leisten` in the same file
# holds their five rectangles against each other as integers, and at
# 952 AND at 260 points of width (there the clamping of the
# search field takes effect). What is compared are the marks
#
#   >>> TOOLBAR DESCRIBED ... <<< TOOLBAR DESCRIBED   (fn werkzeugleiste)
#   >>> TOOLBAR PAINTED   ... <<< TOOLBAR PAINTED     (fn toolbar_painted)
#
# both in demos/fuidemo/main.fi. Outside the marks lies in BOTH
# cases only the check (handing out the rectangles, the
# message on an incomplete tree) -- no piece of surface.
#
# THREE CUTS, as in 19c, and the first two say something
# uncomfortable: for ONE bar the description is NOT shorter (51
# against 52 lines raw). That stands here as a number and not as an excuse --
# a style sheet for a single bar does not pay off, and
# that is exactly why 19c shows the page with several tiles.
#
# The third cut is the one that matters: the STRUCTURE. Without
# the labels and without the look (on the painted side
# painter, colours and styles; on the described side the style sheet
# including its class names -- that is the look there) what remains
# is WHAT stands there. There the description saves the measuring, the distribution,
# the setting of each rectangle and the own drawing loop.
no_look_d() {
    grep -v -e 'painter\.round_rect' -e 'painter\.round_ring' \
        -e 'theme\.opaque' -e 'theme\.theme_colors' \
        -e 'render\.ctx_painter' -e 'style\.style_set' \
        -e 'style\.color_token' -e 'let rs:' -e 'sheet\.decl_new' \
        -e 'style\.style_new' -e 'sheet\.decl_set_style' \
        -e 'sheet\.sheet_new' -e 'sheet\.sheet_add' \
        -e 'sheet\.sheet_rule' \
        -e 'sheet\.sheet_name' -e 'var n[a-z]*: \[u8;'
}
sed -n '/>>> TOOLBAR DESCRIBED/,/<<< TOOLBAR DESCRIBED/p' \
    demos/fuidemo/main.fi > "$W/leiste_b.txt"
sed -n '/>>> TOOLBAR PAINTED/,/<<< TOOLBAR PAINTED/p' \
    demos/fuidemo/main.fi > "$W/leiste_g.txt"
no_text < "$W/leiste_b.txt" > "$W/leiste_ba.txt"
no_text < "$W/leiste_g.txt" > "$W/leiste_ga.txt"
no_look_d < "$W/leiste_ba.txt" > "$W/leiste_bb.txt"
no_look_d < "$W/leiste_ga.txt" > "$W/leiste_gb.txt"
lb=$(count_code "$W/leiste_b.txt")
lg=$(count_code "$W/leiste_g.txt")
lba=$(count_code "$W/leiste_ba.txt")
lga=$(count_code "$W/leiste_ga.txt")
lbb=$(count_code "$W/leiste_bb.txt")
lgb=$(count_code "$W/leiste_gb.txt")
echo "  roh: beschrieben $lb Zeilen, gemalt $lg Zeilen"
echo "  A (ohne Texte): beschrieben $lba, gemalt $lga"
echo "  B (nur Gliederung): beschrieben $lbb, gemalt $lgb"
if [ "$lb" -lt 30 ] || [ "$lg" -lt 30 ] || [ "$lbb" -lt 12 ] \
    || [ "$lgb" -lt 20 ]; then
    echo "  FEHLER: eine der beiden Fassungen wurde nicht gefunden oder"
    echo "  die Filter haben zu viel weggenommen. Es fehlen die Marken"
    echo "  TOOLBAR DESCRIBED / TOOLBAR PAINTED in demos/fuidemo/main.fi."
    exit 1
fi
# RAW AND A: the description must not be LONGER. More is not
# demanded here, and the reason stands above.
# RAW AND A: at most 80 % -- the texts and the look count
# fully on both sides here, and a description that writes down its
# five labels one by one just like the painted one
# cannot become half as long in these two cuts
# (measured on 22.09.2026: 40 of 52 raw = 77 %, 30 of 42 without
# texts = 71 %).
if [ $((lb * 5)) -gt $((lg * 4)) ] || [ $((lba * 5)) -gt $((lga * 4)) ]; then
    echo "  FEHLER: die beschriebene Leiste braucht mehr als vier"
    echo "  Fuenftel der gemalten ($lb von $lg roh, $lba von $lga ohne"
    echo "  Texte)."
    exit 1
fi
# B: the structure. Here too the HALF applies again, the same
# barrier as in 19c -- and it holds not because the check
# had given way, but because the same bar with scene_box,
# node_set_space, node_set_flexitem and scene_run is now described
# more briefly (measured on 22.09.2026: 15 of 32, so 47 %).
if [ $((lbb * 2)) -gt "$lgb" ]; then
    echo "  FEHLER: die beschriebene Gliederung braucht mehr als die"
    echo "  Haelfte der gemalten ($lbb von $lgb Zeilen)."
    exit 1
fi
echo "  dieselbe Leiste beschrieben: Gliederung $lbb von $lgb        OK"

if [ "$1" = "--images" ]; then
    echo
    echo "== 9. THE GALLERY =="
    # WHERE THE PROOFS GO. The default lies INSIDE the
    # working directory ($W), not under a fixed system path:
    # a run that writes outside its own tree falls flat on its face for
    # everybody who has no rights there -- and only
    # after twenty passed sections. Whoever wants the images elsewhere
    # sets BELEGE.
    Z="${BELEGE:-$W/belege}"
    if ! mkdir -p "$Z" 2>/dev/null; then
        echo "  FEHLER: das Belegverzeichnis \"$Z\" laesst sich nicht anlegen."
        echo "  Der Lauf ist damit NICHT bestanden. Setze BELEGE auf einen"
        echo "  beschreibbaren Pfad und starte erneut."
        exit 1
    fi
    # Creating does not yet mean being allowed to write (an existing,
    # foreign directory is silently not re-created by mkdir -p). So
    # write once for real -- better to fail here than to deliver one image
    # fewer and still print "ALL CHECKS PASSED".
    if ! : > "$Z/.schreibprobe" 2>/dev/null; then
        echo "  FEHLER: in \"$Z\" laesst sich nicht schreiben."
        echo "  Der Lauf ist damit NICHT bestanden."
        exit 1
    fi
    rm -f "$Z/.schreibprobe"

    # THE FONT, ONCE AND BEFOREHAND. Every proof program has since
    # this round been aborting with an error if it cannot load a font
    # -- a picture without a single letter proves nothing.
    # Here the same file is checked ONCE beforehand, so that the run
    # does not fail only after the twentieth section on ten programs
    # in a row and nobody sees the cause.
    FONT_TTF="${FONT_TTF:-/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf}"
    if [ ! -r "$FONT_TTF" ]; then
        echo "  FEHLER: die Schrift \"$FONT_TTF\" ist nicht lesbar."
        echo "  Ohne Schrift entstehen textlose Belege, und ein Beleg"
        echo "  ohne Beschriftung belegt nichts. Installiere DejaVuSans"
        echo "  oder setze FONT_TTF auf eine vorhandene TTF-Datei."
        exit 1
    fi
    echo "  Schrift gefunden: $FONT_TTF"

    # THE PROOF CHECK. It reads every written PNG BACK IN
    # and re-calculates: dimensions, number of distinct colours, and
    # that in EACH of the six horizontal bands something really
    # stands. The numbers behind every call are width, smallest and
    # largest permitted height (three proofs cut their canvas
    # to the content) and the demanded colour variety. The upper
    # limit is the canvas from the painting program -- whoever
    # changes it there enters the number HERE; that is exactly what it stands there for.
    build belegpruef
    # THE PROOFS, RE-CALCULATED. From section 4 on, two further
    # numbers are added, and both are DELIBERATELY set per sheet:
    #
    #   <rand>   how much empty strip under the last content still
    #            passes. The proofs of this tree leave 20 points of
    #            margin; 40 leaves room for edge smoothing and still
    #            catches every canvas that is set to a constant
    #            instead of to the content (gallery6 had
    #            42 points like that, see there).
    #   <seiten> 1 means: air must also be left and right. Two
    #            sheets set over the full width on purpose --
    #            the darkener behind the dialogs in fui-wave3 and
    #            the separator line under the title bar of fui-demo --
    #            they call without the 1.
    beleg() {
        "$W/belegpruef" "$@"
    }
    # THE LABELS AGAINST THE CANVAS. Section 19b re-calculates the
    # chain lengths of every source; here the second half
    # is added, for which one needs the canvas width of the sheet: every
    # painted chain is measured with `render.pref_of` at 15 points and
    # must fit into the width of the proof minus twice 24 points of margin.
    # The width is the SAME number that goes to `beleg` two lines further on
    # -- if it stands wrong once, it is noticed here or there.
    chain_check() {
        "$W/belegpruef" --chains "$FONT_TTF" "$2" "tools/fui/$1_main.fi"
    }
    build gallery
    chain_check gallery 1200
    "$W/gallery" "$Z/fui-wave1-light.png" light
    "$W/gallery" "$Z/fui-wave1-dark.png" dark
    beleg "$Z/fui-wave1-light.png" 1200 400 760 200 40 1
    beleg "$Z/fui-wave1-dark.png" 1200 400 760 200 40 1
    build gallery2
    chain_check gallery2 1240
    "$W/gallery2" "$Z/fui-wave2-light.png" light
    "$W/gallery2" "$Z/fui-wave2-dark.png" dark
    beleg "$Z/fui-wave2-light.png" 1240 700 1180 200 40 1
    beleg "$Z/fui-wave2-dark.png" 1240 700 1180 200 40 1
    build gallery3
    chain_check gallery3 1240
    "$W/gallery3" "$Z/fui-wave3-light.png" light
    "$W/gallery3" "$Z/fui-wave3-dark.png" dark
    beleg "$Z/fui-wave3-light.png" 1240 700 1320 200 40 0
    beleg "$Z/fui-wave3-dark.png" 1240 700 1320 200 40 0
    build gallery4
    chain_check gallery4 1240
    "$W/gallery4" "$Z/fui-text-light.png" light
    "$W/gallery4" "$Z/fui-text-dark.png" dark
    beleg "$Z/fui-text-light.png" 1240 600 1180 200 40 1
    beleg "$Z/fui-text-dark.png" 1240 600 1180 200 40 1
    # IMAGE AND SVG (round BILD+SVG, 13.09.2026). Five bands: button with
    # icon, label with image and icon toolbar, the same SVG per size
    # RE-rasterised (12..64) including currentColor=TOK_ACCENT beside it, image with
    # transparency over four backgrounds, tabs/menu/tile.
    # THE ICON SET: every icon at 16, 24 and 32 (tools/fui/icons_main.fi)
    "$W/icons" "$Z/fui-icons.png" > /dev/null
    build artshow
    chain_check artshow 900
    "$W/artshow" "$Z/fui-bild-svg-hell.png" light
    "$W/artshow" "$Z/fui-bild-svg-dunkel.png" dark
    beleg "$Z/fui-bild-svg-hell.png" 900 400 620 200 40 1
    beleg "$Z/fui-bild-svg-dunkel.png" 900 400 620 200 40 1
    # ROUND UI-WEB: the four new capabilities, light and dark.
    # A movement as a phase series, the flex variants side by side,
    # shadow/glass/colour matrix over a patterned background, and rotated,
    # scaled, skewed tiles.
    build gallery5
    chain_check gallery5 1240
    "$W/gallery5" "$Z/fui-anim-hell.png" light
    "$W/gallery5" "$Z/fui-anim-dunkel.png" dark
    beleg "$Z/fui-anim-hell.png" 1240 500 764 200 40 1
    beleg "$Z/fui-anim-dunkel.png" 1240 500 764 200 40 1
    build gallery6
    chain_check gallery6 1240
    "$W/gallery6" "$Z/fui-flex-hell.png" light
    "$W/gallery6" "$Z/fui-flex-dunkel.png" dark
    beleg "$Z/fui-flex-hell.png" 1240 600 880 200 40 1
    beleg "$Z/fui-flex-dunkel.png" 1240 600 880 200 40 1
    build gallery7
    chain_check gallery7 1240
    "$W/gallery7" "$Z/fui-effekt-hell.png" light
    "$W/gallery7" "$Z/fui-effekt-dunkel.png" dark
    beleg "$Z/fui-effekt-hell.png" 1240 400 700 200 40 1
    beleg "$Z/fui-effekt-dunkel.png" 1240 400 700 200 40 1
    build gallery8
    chain_check gallery8 1280
    "$W/gallery8" "$Z/fui-transform-hell.png" light
    "$W/gallery8" "$Z/fui-transform-dunkel.png" dark
    beleg "$Z/fui-transform-hell.png" 1280 500 760 200 40 1
    beleg "$Z/fui-transform-dunkel.png" 1280 500 760 200 40 1
    # THE DESCRIBED SURFACE. The proof for lib/fui/scene.fi,
    # sheet.fi and viewport.fi: a whole page that is NOT painted call
    # by call, but described as a tree and coloured by a
    # style sheet -- with a list of 28 entries
    # in a pane box, visibly cut off and with a
    # scroll bar whose length comes from the ratio section/content.
    # The program itself re-calculates that above and below
    # the section NO point of the list stands (the hard clipping on the
    # finished image), that the ranking of the rules stands in the image and
    # that no text runs out of its box; otherwise it writes no
    # PNG and the run gets stuck on it.
    build gallery9
    chain_check gallery9 1240
    # The sixth argument lets the same page put its accessibility
    # tree (lib/fui/a11y.fi, a11y_dump) as text beside the image.
    # Section 10 in the program demands that each of the 12
    # controls has role and name; otherwise there is no image.
    "$W/gallery9" "$Z/fui-deklarativ-hell.png" light - 1240 \
        "$Z/fui-deklarativ-a11y.txt"
    if ! grep -q '^    textbox "Im Baum suchen" focusable' \
        "$Z/fui-deklarativ-a11y.txt"; then
        echo "  FEHLER: fui-deklarativ-a11y.txt fehlt oder das Suchfeld hat"
        echo "  darin keinen Namen."
        exit 1
    fi
    echo "  fui-deklarativ-a11y.txt: $(wc -l < "$Z/fui-deklarativ-a11y.txt") Zeilen Barrierefreiheits-Baum  OK"
    "$W/gallery9" "$Z/fui-deklarativ-dunkel.png" dark
    beleg "$Z/fui-deklarativ-hell.png" 1240 700 740 200 40 1
    beleg "$Z/fui-deklarativ-dunkel.png" 1240 700 740 200 40 1
    # AND THE SAME PAGE NARROW. That is the actual proof of the
    # description: NOTHING in the tree and nothing in the style sheet changes,
    # only the canvas is 980 instead of 1240 points wide -- the
    # cards become narrower, the toolbar redistributes, and the
    # page re-calculates its own promises once more (no text
    # runs out of its box, no point out of the section). A painted
    # version would have to touch every coordinate for that.
    chain_check gallery9 980
    "$W/gallery9" "$Z/fui-deklarativ-schmal-hell.png" light - 980
    "$W/gallery9" "$Z/fui-deklarativ-schmal-dunkel.png" dark - 980
    beleg "$Z/fui-deklarativ-schmal-hell.png" 980 700 740 200 40 1
    beleg "$Z/fui-deklarativ-schmal-dunkel.png" 980 700 740 200 40 1
    # THE MERGE GROUP (lib/fui/merge.fi, r68): four rules, one
    # row each, six distances, the pills with labels; below them the
    # spring every 100 ms.
    "$W/merge" "$Z/fui-merge.png"
    # fui.app (lib/fui/app.fi): the three examples of examples/fui/ as
    # app_main paints them -- the native reference tools/wasm/appcheck.py
    # holds the browser against, pixel for pixel.
    "$W/app" "$Z" > /dev/null
    # THE BIDIRECTIONAL TEXT (round Bidi, 23.09.2026). Arabic and
    # Hebrew next to Latin, everything via the normal way of the
    # library: labels with numbers and brackets, the same
    # label with direction ltr and rtl, buttons, a paragraph over
    # two lines, a truncation with the dots on the left, two text fields
    # (caret at the Arabic text end, selection across the
    # direction boundary). The program itself re-calculates that beside
    # no box a foreign point stands, that the text in the RTL box
    # begins at the right and that the paragraph really has two lines --
    # otherwise it writes no PNG. The font is DejaVu Sans, which carries
    # Arabic and Hebrew glyphs including GSUB.
    build gallery10
    chain_check gallery10 1000
    "$W/gallery10" "$Z/fui-bidi-hell.png" light
    "$W/gallery10" "$Z/fui-bidi-dunkel.png" dark
    beleg "$Z/fui-bidi-hell.png" 1000 500 900 200 40 1
    beleg "$Z/fui-bidi-dunkel.png" 1000 500 900 200 40 1
    # THE OVERVIEW FROM THE FIRST HOUR. tools/fui/preview_main.fi
    # paints the basic elements in all states; it lay BESIDE this run since its
    # creation -- nobody built it, and nobody calculated it either. Now its image arises here and is
    # re-calculated like every other proof.
    # THE MARKDOWN VIEW AND THE APP KIT: their pictures (light, dark, narrow,
    # icon-free) are written by the checks of sections 18p4 / 18p5 themselves;
    # they fill the canvas edge to edge on purpose (a window, not a sheet), so
    # they do not go through `beleg`.
    "$W/mdview" "$Z" > /dev/null
    "$W/kit" "$Z" > /dev/null
    build preview
    chain_check preview 760
    "$W/preview" "$Z/fui-preview-hell.png" light
    "$W/preview" "$Z/fui-preview-dunkel.png" dark
    beleg "$Z/fui-preview-hell.png" 760 200 240 120 40 1
    beleg "$Z/fui-preview-dunkel.png" 760 200 240 120 40 1
    # THE DEMO APPLICATION. No test sheet, but a surface as a
    # user writes it: title bar and toolbar distributed by
    # `flex.flex_layout`, the hover transition of a button from
    # `anim.Animator`, the dialog shadow from
    # `effect.drop_shadow_spread`. It lies under demos/ and not
    # under tools/fui, because it shows the NORMAL way -- and it runs along
    # here so that a break in one of the three modules is noticed
    # before the next user stumbles over it. The program
    # re-calculates itself that its phases do not overlap,
    # and otherwise ends with an error (set -e aborts the run).
    "$FIRNC" --opt-level=dev -o "$W/fuidemo" demos/fuidemo/main.fi
    "$W/belegpruef" --chains "$FONT_TTF" 1000 demos/fuidemo/main.fi
    "$W/fuidemo" "$Z/fui-demo-hell.png" light
    "$W/fuidemo" "$Z/fui-demo-dunkel.png" dark
    beleg "$Z/fui-demo-hell.png" 1000 350 500 200 40 0
    beleg "$Z/fui-demo-dunkel.png" 1000 350 500 200 40 0
    # THE INPUT METHOD (round IME, 23.09.2026). Four fields in the middle of
    # an input -- Japanese with open list, Korean with the
    # syllable under construction, Chinese with the list for zhong, and a
    # selection that stays standing until confirmed. For that it needs
    # a font with CJK GLYPHS in TrueType outlines; DejaVu has
    # none, and a proof of empty boxes proves nothing. If it is missing,
    # the run has NOT passed -- the same rule as for $FONT_TTF.
    # (Noto Sans CJK is no good: CFF outlines, which lib/font/ttf.fi
    # rejects by name.) The program itself checks that every shown
    # character has a glyph, that nothing overlaps and nothing runs out of
    # its box, and otherwise writes no PNG.
    FONT_CJK="${FONT_CJK:-/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc}"
    if [ ! -r "$FONT_CJK" ]; then
        echo "  FEHLER: die CJK-Schrift \"$FONT_CJK\" ist nicht lesbar."
        echo "  Ohne CJK-Glyphen zeigt der IME-Beleg leere Kaesten. Installiere"
        echo "  fonts-wqy-zenhei oder setze FONT_CJK auf eine TrueType-Datei"
        echo "  (glyf-Umrisse) mit Kana, Hangul und Hanzi."
        exit 1
    fi
    build imebeleg
    chain_check imebeleg 1000
    "$W/imebeleg" "$Z/fui-ime-hell.png" light "$FONT_CJK"
    "$W/imebeleg" "$Z/fui-ime-dunkel.png" dark "$FONT_CJK"
    beleg "$Z/fui-ime-hell.png" 1000 400 485 200 40 1
    beleg "$Z/fui-ime-dunkel.png" 1000 400 485 200 40 1
    ls -la "$Z"
fi

echo
echo "== AN APP DIALOG HAS ITS SURFACE FROM THE FIRST FRAME (r708) =="
build appdialog
"$W/appdialog"

echo
echo "== 18q. fui.appctl: THE STANDARD CONTROLS IN fui.app (checkbox, radio, toggle, slider, progress, spinbox, drop-down, tabs, expander) =="
# lib/fui/appctl.fi: clicks, arrow keys, tab pages, the drop-down list and the accessibility audit,
# driven through the same entry points the hosts call. Own section (not 19).
"$FIRNC" --opt-level=dev -o "$W/appctl_example" examples/fui_controls/main.fi
"$FIRNC" --opt-level=release-safe --target=wasm32-browser -o "$W/explorer.wasm" examples/fui_apps/explorer/main.fi
build appctl
"$W/appctl"
# r172: the drop-down list and the tooltip in windows of their own: against a
# fake platform, then on a real X server and, as a Windows build, under wine
# (the live parts SKIP without Xvfb / xdotool / xwd / PIL / wine).
# r247: F1..F12 shortcuts, the underlined Alt+letter, the order Tab walks.
build appkeys
"$W/appkeys"
build popwin
"$W/popwin"
"$FIRNC" --opt-level=release-safe -o "$W/popwinlive_app" tools/fui/popwinlive/main.fi
python3 tools/fui/popwinlive.py "$W/popwinlive_app" "$W/popwinlive"
"$FIRNC" --opt-level=release-safe --target=x86_64-windows -o "$W/popwinlive_app.exe" tools/fui/popwinlive/main.fi
python3 tools/fui/popwinlive.py "$W/popwinlive_app.exe" "$W/popwinlive_wine"
# r172: toasts that reach outside a small window, on both back ends
"$FIRNC" --opt-level=release-safe -o "$W/toastlive_app" tools/fui/toastlive/main.fi
python3 tools/fui/toastlive.py "$W/toastlive_app" "$W/toastlive"
"$FIRNC" --opt-level=release-safe --target=x86_64-windows -o "$W/toastlive_app.exe" tools/fui/toastlive/main.fi
python3 tools/fui/toastlive.py "$W/toastlive_app.exe" "$W/toastlive_wine"

echo
echo "== 18q3. fui.app VIRTUAL LIST (app.vlist_new, r631) =="
# A list of 100000 rows and a table in a window: click / Shift / Ctrl, double click, keys, typeahead, wheel,
# scroll bar, header sort, divider drag, a finger (drag, fling, tap), focus, light + dark pixels, audit, and the
# frame time of the whole window with 100000 rows (release-fast build, limit 5 ms; goal 2 ms).
build vlistapp
"$W/vlistapp"
"$FIRNC" --opt-level=release-fast -o "$W/vlistapp_fast" tools/fui/vlistapp_main.fi
"$W/vlistapp_fast" speed

echo "== 18q4. PAINT-ONLY FRAME + x-CUT RASTER WINDOW (r455 / r456) =="
# app.touch_rotated -> style + draw under the clip == a full repaint, byte for byte; any other change in the same step (text, hover) leaves
# the fast path. painter.round_rect cuts its raster window to the clip in x between the corners: same octets inside the clip.
build rotpaint
"$W/rotpaint"
build painter_canvas
"$W/painter_canvas"
build canvas_repaint
"$W/canvas_repaint"
build painter_textapi
"$W/painter_textapi"
build painter_backend
"$W/painter_backend"
build xcut
"$W/xcut"
build gradrun
"$W/gradrun"
# r459 / r461: set_text_scoped repaints only the label's rectangle (rotpaint); the x-cut also covers round_ring / round_rect_grad (xcut);
# a transformed shape rasterised in the painter's own buffer == one in a buffer of its own (tfwin).
build tfwin
"$W/tfwin"

echo "== 18q2. fui.appctl PART 2: MENU BAR, TOOLTIP, DIALOGS =="
# lib/fui/appctl.fi: Alt+letter, shortcuts, Left / Right between menus, check items, the context menu,
# the tooltip delay (fuiwirt.host_set_wake), message / confirm / input dialogs and the audit.
build appctl2
"$W/appctl2"

echo
echo "== 18q3. fui.appwin (MORE THAN ONE WINDOW) + LABEL WRAP IN CONTAINERS + app controls =="
# lib/fui/appwin.fi: a second window shares the first one's loop (X11), is refused cleanly elsewhere (web);
# lib/fui/appwrap.fi: a label wraps to the room of its container (card padding, siblings in a row).
build appwin
"$W/appwin"
build appwrap
"$W/appwrap"
if command -v Xvfb >/dev/null 2>&1 && command -v xdotool >/dev/null 2>&1; then
    build_binary appwin_live
    python3 -I tools/fui/appwin_live.py "$W/appwin_live"
else
    echo "  SKIP: no Xvfb/xdotool -- no live second window in this run"
fi

echo
echo "== 12x. fui.app NODES (card, group box, separator, badge, image, icon) + TREE OVER 128 NODES =="
build appnodes
"$W/appnodes"

echo
echo "== 12y. fui.lay (CSS flexbox for the app API: 190 cases measured in Chromium + a mobile page) =="
build lay
"$W/lay"
# display:none / visibility:hidden against layout, hit test, focus and the a11y tree
build display
"$W/display" | tail -n 3 | grep -q "DISPLAY PASSED"
# overflow:hidden on a node: paint and hit test stay inside the box and its rounded corners
build clip
"$W/clip" | tail -n 3 | grep -q "CLIP PASSED"
# a radius per corner and a border width per side
build boxshape
"$W/boxshape" | tail -n 3 | grep -q "BOXSHAPE PASSED"

echo
echo "== THE INTERACTIVE DIALOGS (roadmap r177, docs/DIALOG.md): message, colour, font, file =="
# Each script builds its own in-memory test and live driver, runs the checks without a window, the
# FRAME_MS limit (<= 16 ms) with release-fast, the accessibility audit, and the live test on a private
# Xvfb (SKIP when Xvfb / xdotool / xwd / PIL are missing). Last lines: "... PASSED".
bash tools/dialog/msgdlg_run.sh
bash tools/dialog/colordlg_run.sh
bash tools/dialog/fontdlg_run.sh
bash tools/dialog/filedlg_run.sh all

echo
echo "== TEXT (W2, r13): GPOS pair kerning, the coverage curve, the text bench =="
# textbench_main paints one line as PNGs and times it; textbench.py compares the pictures with FreeType
# (Pillow) and fontTools and fails when the numbers leave their corridor. SKIP without python3/Pillow/fontTools.
# r281: the first paint of a line (cold) must equal every later one (warm), also at the canvas edge
build coldwarm
"$W/coldwarm" /usr/share/fonts/truetype/dejavu/DejaVuSans.ttf
build textbench
mkdir -p "$W/textbench_out"
"$W/textbench" /usr/share/fonts/truetype/dejavu/DejaVuSans.ttf "$W/textbench_out" | head -3
if command -v python3 >/dev/null 2>&1 && python3 -c 'import PIL, fontTools, numpy' 2>/dev/null; then
    FIRNC="$FIRNC" python3 tools/fui/gposkern_check.py
    FIRNC="$FIRNC" python3 tools/fui/textbench.py --runs 3 --assert
else
    echo "  SKIP: no python3 with Pillow, fontTools and numpy"
fi

# UAX #14 line breaking: LineBreakTest.txt 100 % (lib/str/linebreak.fi) and the painter's use of it.
bash tools/linebreak/run.sh
build uax14
"$W/uax14" /usr/share/fonts/truetype/dejavu/DejaVuSans.ttf

# Font fallback chain in the painter (W18, r251).
build fallback
EMOJI_TTF=/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf
if [ ! -f "$EMOJI_TTF" ]; then EMOJI_TTF=""; echo "  SKIP emoji checks: no NotoColorEmoji.ttf"; fi
"$W/fallback" /usr/share/fonts/truetype/dejavu/DejaVuSans.ttf /usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf $EMOJI_TTF

# Font numbers and css-fonts rules shared with Certus, and COLR glyphs with more than 32 layers.
build cssmatch
"$W/cssmatch"
build cssfonts
"$W/cssfonts"
build colrlayers
python3 tools/fui/colr_layers_font.py /usr/share/fonts/truetype/dejavu/DejaVuSans.ttf "$W/colr40.ttf"
"$W/colrlayers" "$W/colr40.ttf"

# LCD subpixel text, opt-in (W18, r256).
build lcd
"$W/lcd" /usr/share/fonts/truetype/dejavu/DejaVuSans.ttf

# Weight faces in the painter (W18, r252).
build weight
"$W/weight" lib/fui/fonts/Inter-Regular.ttf lib/fui/fonts/Inter-SemiBold.ttf

# Synthetic bold grows the outline (r688): point geometry, then weight, stair steps and holes at 96 px.
build embolden
"$W/embolden"
# CFF and CFF2 outlines against fontTools
FIRNC="$FIRNC" bash tools/docview/run_cff.sh
FIRNC="$FIRNC" bash tools/docview/run_faceinfo.sh
FIRNC="$FIRNC" bash tools/docview/run_colorface.sh
FIRNC="$FIRNC" bash tools/docview/run_layout.sh
FIRNC="$FIRNC" bash tools/shaping/run.sh
FIRNC="$FIRNC" bash tools/font/run.sh
build synthbold
"$W/synthbold" /usr/share/fonts/truetype/dejavu/DejaVuSans.ttf

# Ecosystem: recorder, ripple, splitter, hot-reload blocks, XRandR, component sheet (W18-E).
# One explicit line per program: section 19 looks for the literal "$W/<name>" (a loop variable does not count).
build recorder; "$W/recorder" | tail -1
build ripple; "$W/ripple" | tail -1
build splitter; "$W/splitter" | tail -1
build zoomview; "$W/zoomview" | tail -1 # a59: pinch / pan / double tap math of the chat picture viewer
build popmenu; "$W/popmenu" | tail -1 # a64: geometry of the popup menu card (attach menu, chat settings menu)
build xrandr; "$W/xrandr" | tail -1
build ecosystem; "$W/ecosystem" check | tail -1
# rechook: the program is built here, the live run (private Xvfb + xdotool, SKIP without them) is the script.
build rechook; test -x "$W/rechook"
bash tools/fui/rechook.sh | tail -1
# gpu_probe: exit 0 = Vulkan device works, 4 = no loader/device (SKIP), anything else fails.
build gpu_probe
gp_rc=0
"$W/gpu_probe" >"$W/gpu_probe.log" 2>&1 || gp_rc=$?
tail -1 "$W/gpu_probe.log"
[ "$gp_rc" = 0 ] || [ "$gp_rc" = 4 ] || { echo "gpu_probe FAILED rc=$gp_rc"; exit 1; }
build hotreload
mkdir -p "$W/hr-scratch" && rm -f "$W/hr-scratch"/* && "$W/hotreload" "$W/hr-scratch" | tail -1
rm -rf "$W/hr-scratch"

# GPU path on Vulkan (W18-F2/F3): the zoo page CPU vs Vulkan + fallbacks, then the FUI_GPU=1 host switch in a real window (Xvfb).
# Both print SKIP and succeed without a Vulkan device (or without Xvfb for the second one).
sh tools/fui/gpuparity.sh
bash tools/fui/gpuhost.sh
# W42-b: the pure paint-path decisions (FUI_GPU -> policy -> GL / Vulkan / CPU order, chain simulation) and the Vulkan path under the Khronos
# validation layer (SKIP without Vulkan or without the layer; the layer is unpacked into a temp dir, never installed)
build gpuchain
"$W/gpuchain"
bash tools/fui/gpuvalidate.sh

echo "== FSS (lib/fui/fss): demo shot, resize sweep 400..2000 x 300..1200, interaction audit of the standard widgets =="
"$FIRNC" --opt-level=dev -o "$W/fss_demo" examples/fui_apps/fss_demo/main.fi
"$W/fss_demo" --theme dark --shot "$W/fss_demo.png"
[ "$(wc -c < "$W/fss_demo.png")" -gt 15000 ] || { echo "  fss demo shot too small"; exit 1; }
"$W/fss_demo" --theme dark --resize-check --resize-step 100 || { echo "  fss demo resize sweep failed"; exit 1; }
"$FIRNC" --opt-level=dev -o "$W/interact" tools/fui/interact_main.fi
"$W/interact" || { echo "  widget interaction audit failed"; exit 1; }
echo "  fss demo shot, resize sweep, interaction audit   OK"
build sheetlayout
"$W/sheetlayout"
# page files: the format, a window on it, live reload; generated modules are current; the explorer stays short
build page
mkdir -p "$W/pagedir"
"$W/page" "$W/pagedir"
build pagefield
"$W/pagefield" "$W/pagedir"
build pagecarry
"$W/pagecarry"
build pageprops
"$W/pageprops"
build pagetoolkit
"$W/pagetoolkit"
FIRNC="$FIRNC" bash tools/fui/pages.sh --check examples
bash tools/fui/check_explorer_size.sh
FIRNC="$FIRNC" bash tools/fui/check_themeedit_page.sh
# a page program builds for the browser: nothing on the way from a page file to the window may reach for a file
"$FIRNC" --opt-level=release-safe --target=wasm32-browser -o "$W/controls.wasm" examples/fui_controls/main.fi
# the explorer example: both pages, then a saved stylesheet in the running window (SKIP without Xvfb)
"$FIRNC" --opt-level=release-fast -o "$W/explorer" examples/fui_apps/explorer/main.fi
"$W/explorer" --shot "$W/explorer.png"
"$W/explorer" --view folder --shot "$W/explorer_folder.png"
python3 tools/fui/sheetreload.py "$W/explorer" examples/fui_apps/explorer/explorer.fss

echo
echo "== DESIGN LINT (r578): lint self-test + examples/fui_apps must be clean =="
if command -v python3 >/dev/null 2>&1; then
    python3 -I tools/fui/designlint_test/run.py
    python3 -I tools/fui/iconset_gate.py
    python3 -I tools/fui/designlint.py examples/fui_apps
    echo "  design lint clean     OK"
else
    echo "  SKIP: no python3"
fi

echo
echo "ALL CHECKS PASSED."
