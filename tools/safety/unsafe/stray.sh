# SPDX-License-Identifier: MPL-2.0
# Sourced by the doc gates (llmdoc, book): a sample that spells no raw pointer
# type must compile without an unsafe diagnostic.

# stray_unsafe <source> <compiler log>: succeeds when the log reports raw
# pointer use the source never wrote.
stray_unsafe() {
    grep -q "only allowed inside an 'unsafe' block" "$2" || return 1
    ! sed -e 's|//.*||' -e 's/\*\(mut \)\{0,1\}self\b//g' "$1" \
        | grep -qE '(:|->|\bas|\[)[[:space:]]*\*[[:space:]]*(mut )?[A-Za-z_\[(*]'
}
