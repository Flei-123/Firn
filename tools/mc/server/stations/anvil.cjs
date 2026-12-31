// SPDX-License-Identifier: MPL-2.0
// Anvil: price, result, renaming and paying.
'use strict'
const { setUp, open, inv } = require('./common.cjs')

const slot = (n) => inv(2, n)

async function see(a, bot, out, key) {
  await a.sync()
  out[key] = { ...a.contents(), cost: bot.w.props[0], level: bot.w.level }
}

// Puts two inventory stacks on the anvil, looks, and takes them back.
async function pair(a, bot, out, key, left, right) {
  await a.left(slot(left))
  await a.left(0)
  await a.left(slot(right))
  await a.left(1)
  await see(a, bot, out, key)
  await a.shift(0)
  await a.shift(1)
}

const gear = (enchantments, extra) => ({ enchantments, ...extra })

const STOCK = [
  [9, 'iron_pickaxe', 1, { damage: 200 }], [10, 'iron_ingot', 9],
  [11, 'diamond_sword', 1, gear([['sharpness', 2]])], [12, 'diamond_sword', 1, gear([['sharpness', 2], ['looting', 1]], { damage: 100 })],
  [13, 'diamond_sword', 1, gear([['smite', 3]])], [14, 'enchanted_book', 1, { stored: [['unbreaking', 3], ['mending', 1]] }],
  [15, 'enchanted_book', 1, { stored: [['protection', 4]] }], [16, 'diamond_sword', 1, gear([['knockback', 1]], { repairCost: 63 })],
]

async function anvil(a, bot, out) {
  await setUp(a, 'anvil', STOCK)
  await a.command('gamemode survival')
  await a.command('experience set @s 30 levels')
  await open(a, 'anvil')
  out.anvil_window = a.window()
  await pair(a, bot, out, 'anvil_material', 9, 10)
  await pair(a, bot, out, 'anvil_same_enchant', 11, 12)
  await pair(a, bot, out, 'anvil_incompatible', 11, 13)
  await pair(a, bot, out, 'anvil_book', 9, 14)
  await pair(a, bot, out, 'anvil_wrong_book', 9, 15)
  await pair(a, bot, out, 'anvil_too_expensive', 16, 11)
  await a.left(slot(11))
  await a.left(0)
  bot.wire.rename('Sting §<"1">')
  await a.settle()
  await see(a, bot, out, 'anvil_rename')
  await a.shift(2)
  await see(a, bot, out, 'anvil_paid')
  // material repair takes only as many ingots as needed
  await pair(a, bot, out, 'anvil_after', 9, 10)
  await a.left(slot(9))
  await a.left(0)
  await a.left(slot(10))
  await a.left(1)
  bot.wire.rename('')
  await a.settle()
  await a.shift(2)
  await see(a, bot, out, 'anvil_repaired')
  await a.close()
  out.anvil_closed = a.contents()
}

module.exports = { anvil }
