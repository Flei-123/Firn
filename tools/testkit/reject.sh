# tools/testkit/reject.sh -- shared by the *_compare.sh scripts (needs $FIRNC).
#
# firnc1 rejects some programs in an earlier stage than firnc0 does (attribute placement is a
# parser error there, a checker error here). The dump then fails on one side only although both
# compilers refuse the program; which message they print is compared by diff_c0c1.sh.
rejected_by_both() { # <dump exit code> <file>
    [ "$1" -eq 1 ] && ! "$FIRNC" check "$2" >/dev/null 2>&1
}
