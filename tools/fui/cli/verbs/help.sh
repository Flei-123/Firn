# SPDX-License-Identifier: MPL-2.0
. "$FUI_CLI/verbs/new.sh"

verb_help() {
    local targets templates
    targets=$(fui_registered_targets | paste -sd,)
    templates=$(new_templates | paste -sd'|')
    cat <<USAGE
usage:
  fui new <name> [--template $templates] [--dir DIR]
  fui run [DIR] [--target native|web] [--opt LEVEL] [-- APP ARGS]
  fui dev [DIR] [--target native|web] [--opt LEVEL] [-- APP ARGS]
  fui build [DIR] [--targets $targets] [--out DIR] [--verify] [--limit PCT] [--opt LEVEL] [--abi ABI]
  fui verify [DIR] [--targets native,web,android] [--out DIR] [--limit PCT] [--abi ABI]
  fui targets
exit codes: 0 ok, 1 build failed, 2 usage, 3 verification failed, 4 target/tool unavailable, 5 manifest error
USAGE
}
