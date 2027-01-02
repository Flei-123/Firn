# Sourced by test.sh (and by each generated stage script): routes every test script through the
# shared skipper. Without it the scripts run as they are written.
. "$(dirname "${BASH_SOURCE[0]}")/skip.sh"
[ -z "$TESTSKIP_SHARED" ] || . "$TESTSKIP_SHARED/hooks.sh"
