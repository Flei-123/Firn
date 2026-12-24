#!/usr/bin/env bash
# The cheap checks before a push to main, run by the git pre-push hook
# (install: bash tools/gate/install_hooks.sh, bypass: git push --no-verify).
# stdin: git's "<local ref> <local sha> <remote ref> <remote sha>" lines.
set -uo pipefail
cd "$(git rev-parse --show-toplevel)" || exit 1

tip=""
base=""
while read -r _ local_sha remote_ref remote_sha; do
    [ "$remote_ref" = refs/heads/main ] || continue
    case "$local_sha" in *[!0]*) tip=$local_sha; base=$remote_sha ;; esac
done
[ -n "$tip" ] || exit 0
if [ "$tip" != "$(git rev-parse HEAD)" ]; then
    echo "pre-push: the checks read the working tree, push from the checkout of $tip" >&2
    exit 1
fi

export FIRNC="$PWD/compiler/target/release/firnc" FIRNLIB="$PWD/lib"
if [ ! -x "$FIRNC" ]; then
    echo "pre-push: build the compiler first ($FIRNC is missing)" >&2
    exit 1
fi

mapfile -t changed < <(git diff --name-only --diff-filter=d "$base" "$tip")
mapfile -t formatted < <(comm -12 <(printf '%s\n' "${changed[@]}" | sort) <(bash tools/fmt/sources.sh | sort))
mapfile -t tests < <(printf '%s\n' "${changed[@]}" | grep -E '^tests/(neg/)?[^/]+\.fi$')

failed=()
[ "${#formatted[@]}" -eq 0 ] || bash tools/gate/checks/fmt.sh "${formatted[@]}" || failed+=(fmt)
[ "${#tests[@]}" -eq 0 ] || bash tools/gate/checks/test_headers.sh "${tests[@]}" || failed+=(test_headers)
bash tools/hygiene/check.sh || failed+=(hygiene)
bash tools/english/no_german_ci.sh . || failed+=(no_german)

[ "${#failed[@]}" -eq 0 ] && exit 0
echo "pre-push: red: ${failed[*]} (bypass: git push --no-verify)" >&2
exit 1
