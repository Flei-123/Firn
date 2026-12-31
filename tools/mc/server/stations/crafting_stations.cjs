// SPDX-License-Identifier: MPL-2.0
// Stonecutter, grindstone and smithing table.
'use strict'
const { setUp, open, inv } = require('./common.cjs')

async function see(a, bot, out, key) {
  await a.sync()
  out[key] = { ...a.contents(), props: { ...bot.w.props } }
}

async function stonecutter(a, bot, out) {
  await setUp(a, 'stonecutter', [[9, 'stone', 10], [10, 'dirt', 3]])
  await open(a, 'stonecutter')
  out.cutter_window = a.window()
  await a.shift(inv(1, 9))
  await see(a, bot, out, 'cutter_input')
  for (const choice of [0, 1, 2]) {
    bot.wire.button(bot.w.id, choice)
    await a.settle()
    await see(a, bot, out, `cutter_choice_${choice}`)
  }
  await a.left(1)
  await see(a, bot, out, 'cutter_taken')
  await a.left(inv(1, 20))
  await a.shift(1)
  await see(a, bot, out, 'cutter_shifted')
  await a.shift(inv(1, 10))
  await see(a, bot, out, 'cutter_no_recipe')
  await a.close()
  out.cutter_closed = a.contents()
}

const worn = (damage, enchantments, repairCost) => ({ damage, enchantments, repairCost })

async function grindstone(a, bot, out) {
  await setUp(a, 'grindstone', [
    [9, 'iron_pickaxe', 1, worn(200, [['efficiency', 3], ['vanishing_curse', 1]], 3)],
    [10, 'iron_pickaxe', 1, worn(120, [['unbreaking', 2]])],
    [11, 'enchanted_book', 1, { stored: [['sharpness', 4]] }],
    [12, 'diamond', 5],
  ])
  await open(a, 'grindstone')
  out.grind_window = a.window()
  await a.shift(inv(2, 9))
  await see(a, bot, out, 'grind_one')
  await a.shift(inv(2, 10))
  await see(a, bot, out, 'grind_pair')
  await a.shift(2)
  await see(a, bot, out, 'grind_taken')
  await a.shift(inv(2, 11))
  await see(a, bot, out, 'grind_book')
  await a.shift(inv(2, 12))
  await see(a, bot, out, 'grind_refused')
  await a.close()
  out.grind_closed = a.contents()
}

async function smithing(a, bot, out) {
  await setUp(a, 'smithing_table', [
    [9, 'netherite_upgrade_smithing_template', 2], [10, 'diamond_pickaxe', 1, worn(30, [['fortune', 3]])], [11, 'netherite_ingot', 2],
    [12, 'coast_armor_trim_smithing_template', 3], [13, 'iron_chestplate', 1], [14, 'quartz', 4], [15, 'dirt', 3],
  ])
  await open(a, 'smithing_table')
  out.smith_window = a.window()
  for (const slot of [9, 10, 11]) await a.shift(inv(3, slot))
  await see(a, bot, out, 'smith_upgrade')
  bot.w.worldEvents = []
  await a.shift(3)
  await see(a, bot, out, 'smith_upgraded')
  out.smith_sound = (bot.w.worldEvents || []).includes(1044)
  await a.shift(0)
  for (const slot of [12, 13, 14]) await a.shift(inv(3, slot))
  await see(a, bot, out, 'smith_trim')
  await a.left(3)
  await a.left(inv(3, 20))
  await see(a, bot, out, 'smith_trimmed')
  // the same trim a second time is no recipe
  await a.shift(inv(3, 20))
  await see(a, bot, out, 'smith_same_trim')
  await a.shift(inv(3, 15))
  await see(a, bot, out, 'smith_refused')
  await a.close()
  out.smith_closed = a.contents()
}

module.exports = { stonecutter, grindstone, smithing }
