#!/usr/bin/env bash
# tools/mc/play/run_screen_books.sh -- book editor, signing, reading and the lectern against the official 1.20.1 server; the server's
# item and block data are the check. Prints `RESULT mc-screen-books`.
set -uo pipefail
GATE=mc-screen-books
. "$(dirname "$0")/screen_env.sh"
MID=213; LEFT=117 # GUI pixels: middle of the window and left edge of the 192 px book
screen_click() { click_at $(( $1 * GUI_S )) $(( $2 * GUI_S )); }
opened() { wait_log "$W/client.out" "mcplay: book screen mode=$1" 30 || bad "book screen mode $1 did not open"; sleep 2; }
# use the held item / the block under the crosshair (the mouse is already captured)
use() { click_at $((WIN_W / 2)) $((WIN_H / 2)) 3; }
start_server
start_client
cmd "clear $NAME"
cmd "give $NAME minecraft:writable_book"
cmd "tp $NAME 0.5 -60 0.5 0 -30"
sleep 3
click_at $((WIN_W / 2)) $((WIN_H / 2)) 1
use
opened 2
xdotool type --delay 150 "hello firn"
sleep 3
shot editor
if [ "${SCREEN_NEG:-0}" != 1 ]; then screen_click $(( MID + 51 )) 206; else key Escape; fi   # Done
sleep 3
server_data "the typed page is on the server" "data get entity $NAME Inventory" 'pages: \["hello firn"\]'

use
sleep 3
screen_click $(( MID - 51 )) 206   # Sign
sleep 2
xdotool type --delay 150 "Diary"
sleep 3
shot signing
screen_click $(( MID - 51 )) 206   # Sign and Close
sleep 3
server_data "signing makes a written book" "data get entity $NAME Inventory" 'written_book.*title: "Diary"|title: "Diary".*written_book'

use
opened 0
shot reading
key Escape
sleep 2

cmd "clear $NAME"
cmd "setblock 0 -60 2 minecraft:lectern[has_book=true,facing=north]{Book:{id:\"minecraft:written_book\",Count:1b,tag:{title:\"L\",author:\"A\",pages:['{\"text\":\"one\"}','{\"text\":\"two\"}']}}}"
cmd "tp $NAME 0.5 -60 0.5 0 35"
sleep 3
use
opened 1
shot lectern
if [ "${SCREEN_NEG:-0}" != 1 ]; then screen_click $(( LEFT + 127 )) 165; fi   # next page
sleep 3
server_data "the lectern turned its page" "data get block 0 -60 2 Page" 'data: 1$'
shot lectern_two
screen_click $(( MID + 51 )) 206   # Take Book
sleep 3
server_data "the book was taken off the lectern" "data get entity $NAME Inventory" 'written_book'
finish
