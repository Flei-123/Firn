// SPDX-License-Identifier: MPL-2.0
// Enchanting table: slots and payment. The offers themselves come from a random seed per server, so they are only checked for
// their shape here; enchant_offers_test compares the algorithm with the jar.
'use strict'
const { setUp, open } = require('./common.cjs')

const slot = (n) => 2 + n - 9
// An item without its NBT: what got rolled differs between two servers.
const bare = (s) => (s ? s.replace(/\{.*\}/, '{enchanted}') : s)

async function see(a, bot, out, key) {
  await a.sync()
  const c = a.contents()
  const p = bot.w.props
  out[key] = {
    slots: c.slots.split(' ').map(bare).join(' '),
    offered: [0, 1, 2].map((i) => p[i] > 0),
    hinted: [4, 5, 6].map((i) => p[i] >= 0),
    level: bot.w.level,
  }
}

async function enchanting(a, bot, out) {
  await setUp(a, 'enchanting_table', [[9, 'iron_sword', 1], [10, 'lapis_lazuli', 10], [11, 'stick', 2]])
  await a.command('gamemode survival')
  await a.command('experience set @s 10 levels')
  await open(a, 'enchanting_table')
  out.table_window = a.window()
  await see(a, bot, out, 'table_empty')
  await a.shift(slot(9))
  await see(a, bot, out, 'table_item')
  bot.wire.button(bot.w.id, 0)
  await a.settle()
  await see(a, bot, out, 'table_without_lapis')
  await a.shift(slot(10))
  bot.wire.button(bot.w.id, 0)
  await a.settle()
  await see(a, bot, out, 'table_enchanted')
  await a.shift(0)
  await a.shift(slot(11))
  await see(a, bot, out, 'table_refused')
  await a.close()
}

module.exports = { enchanting }
