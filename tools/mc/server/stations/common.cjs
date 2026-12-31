// SPDX-License-Identifier: MPL-2.0
// Shared steps of the work window cases.
'use strict'

// Every case stands on its own spot, two blocks north of the bot.
const SPOTS = { stonecutter: -3, grindstone: -2, smithing_table: -1, anvil: 0, enchanting_table: 2, brewing_stand: 3, loom: -4 }
const HELD = 36

// Empties the inventory, puts the block down and fills window 0 slots with [slot, item, count, tag].
async function setUp(a, block, stock) {
  await a.command('gamemode creative')
  for (let slot = 9; slot <= 44; slot++) await a.give(slot, null)
  await a.give(HELD, block, 1)
  await a.hold(HELD)
  await a.use(SPOTS[block], -1, -2)
  for (const [slot, name, count, tag] of stock) await a.give(slot, name, count, tag)
  await a.sync()
}

async function open(a, block) {
  await a.use(SPOTS[block], 0, -2)
  await a.sync()
}

// Slot of a window with `inputs` input slots and one result that shows window 0 slot `slot`.
const inv = (inputs, slot) => inputs + 1 + slot - 9

module.exports = { SPOTS, setUp, open, inv }
