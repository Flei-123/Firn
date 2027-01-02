#!/usr/bin/env bash
# usage: unsafe_wrapper.sh <module>           -- prints a program that type-checks the module.
#        unsafe_wrapper.sh --flags <module>   -- prints the compiler flags it needs.
# A platform variant (lib/@<os>/x.fi, module "@<os>.x") has no import path of its
# own: the loader picks it for "x" when the program is built for that target. The
# same holds for a suffix variant (lib/x.windows.fi, module "x.windows").
# A test substitute (lib/x.testing.fi, module "x.testing") replaces "x" under --test.
# A method module asked for by name must not be imported twice.
flags=
if [ "$1" = "--flags" ]; then
    flags=1
    shift
fi
case "$1" in
    @android.*) target=--target=x86_64-android ;;
    @web.*) target=--target=wasm32-browser ;;
    @windows.* | *.windows) target=--target=x86_64-windows ;;
    *.testing) target=--test ;;
    *) target= ;;
esac
if [ -n "$flags" ]; then
    echo "$target"
    exit 0
fi
module=$1
case "$module" in @*) module=${module#*.} ;; esac
module=${module%.windows}
module=${module%.testing}
source=$(sed -e "/^import $module\$/d" -e "s/@MODULE@/$module/" "$(dirname "$0")/unsafe_wrapper.fi.in")
# Under --test the runner is the entry point, and a run without any test is an error.
case "$1" in *.testing) source=$(sed -e "/^fn main/,/^}/d" <<<"$source")$'\n#[test]\nfn audit_entry() {}' ;; esac
printf '%s\n' "$source"
