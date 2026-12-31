// SPDX-License-Identifier: MPL-2.0
// Loom: pattern choice by button, pattern items, the layer limit and shift-clicks.
'use strict'
const { setUp, open, inv } = require('./common.cjs')

const slot = (n) => inv(3, n)
const RESULT = 3
const PATTERN_SLOT = 2
const MANY = 6
// where a shift-click puts the result first
const LAST_HOTBAR = 39

async function see(a, bot, out, key) {
  await a.sync()
  out[key] = { ...a.contents(), choice: bot.w.props[0] }
}

async function press(a, bot, id) {
  bot.wire.button(bot.w.id, id)
  await a.settle()
}

async function loom(a, bot, out) {
  await setUp(a, 'loom', [
    [9, 'white_banner', 1], [10, 'red_dye', 8], [11, 'creeper_banner_pattern', 1], [12, 'globe_banner_pattern', 1],
    [13, 'dirt', 2], [14, 'blue_dye', 2],
  ])
  await open(a, 'loom')
  out.loom_window = a.window()
  await a.shift(slot(9))
  await a.shift(slot(10))
  await see(a, bot, out, 'loom_loaded')
  await press(a, bot, 5)
  await see(a, bot, out, 'loom_chosen')
  await press(a, bot, 99)
  await see(a, bot, out, 'loom_bad_button')
  await a.shift(slot(11))
  await see(a, bot, out, 'loom_item_pattern')
  await a.shift(PATTERN_SLOT)
  await see(a, bot, out, 'loom_item_removed')
  await press(a, bot, 2)
  await a.shift(RESULT)
  await see(a, bot, out, 'loom_taken')
  await a.shift(slot(13))
  await see(a, bot, out, 'loom_refused')
  // layer after layer on the same banner until the loom stops
  await a.left(LAST_HOTBAR)
  await a.left(slot(20))
  for (let layer = 0; layer < MANY; layer++) {
    await a.left(slot(20))
    await a.left(0)
    await press(a, bot, layer)
    await a.left(RESULT)
    await a.left(slot(20))
    await see(a, bot, out, `loom_layer_${layer}`)
  }
  await a.close()
  out.loom_closed = a.contents()
}

module.exports = { loom }
