#!/usr/bin/env bash
# tools/mc/play/double_jump.sh -- toggles flying in the window under the pointer: two presses of jump, each long enough for a
# slow frame to see it, the second within the 7 ticks vanilla allows.
xdotool keydown space; sleep 0.08; xdotool keyup space; sleep 0.12; xdotool keydown space; sleep 0.1; xdotool keyup space
