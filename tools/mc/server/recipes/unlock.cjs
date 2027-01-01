// SPDX-License-Identifier: MPL-2.0
// What unlocks: items in the inventory, a crafted result, standing in water.
'use strict'
const { takeAdded } = require('./book_watch.cjs')

const HOTBAR = 36
const UNLOCK_TICKS = 5

async function unlockByItems(a, bot, out) {
  takeAdded(bot.book)
  for (const item of ['oak_log', 'oak_planks', 'stick', 'cobblestone', 'raw_iron', 'iron_ingot', 'netherite_ingot', 'string', 'wheat']) {
    await a.give(HOTBAR, item, 1)
    await a.ticks(UNLOCK_TICKS)
    out[`unlock ${item}`] = takeAdded(bot.book)
    await a.give(HOTBAR, null)
    await a.ticks(UNLOCK_TICKS)
  }
}

async function unlockByWater(a, bot, out) {
  takeAdded(bot.book)
  await a.command('setblock ~ ~ ~ water')
  await a.ticks(UNLOCK_TICKS * 2)
  out['unlock water'] = takeAdded(bot.book)
  await a.command('setblock ~ ~ ~ air')
  await a.ticks(UNLOCK_TICKS)
}

module.exports = { unlockByItems, unlockByWater }
