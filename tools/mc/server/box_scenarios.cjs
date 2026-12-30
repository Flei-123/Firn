// SPDX-License-Identifier: MPL-2.0
// What the container bot does; every `out[name] = ...` is compared between vanilla and Firn.
'use strict'
const { sleep } = require('./box_api.cjs')

const tool = { damage: 5, enchantments: [['efficiency', 3]] }

// Hotbar slots (window 0 numbering) of the blocks to place.
const BLOCKS = { crafting_table: 36, chest: 37, furnace: 38, barrel: 39, hopper: 40, dispenser: 41, shulker_box: 42, trapped_chest: 43, ender_chest: 44 }
const MATERIALS = [[9, 'oak_planks', 64], [10, 'iron_ore', 3], [11, 'coal', 4], [12, 'cobblestone', 20], [13, 'diamond_pickaxe', 1, tool], [14, 'oak_log', 5], [15, 'birch_planks', 8], [16, 'lava_bucket', 1]]

async function prepare(a) {
  for (const [name, slot] of Object.entries(BLOCKS)) await a.give(slot, name, name === 'chest' ? 8 : 1)
  for (const [slot, name, count, tag] of MATERIALS) await a.give(slot, name, count, tag)
  await a.sync()
}

// Put the block of a hotbar slot on the ground at the offset (the clicked block is the ground under it).
async function place(a, name, x, z) {
  await a.hold(BLOCKS[name])
  await a.use(x, -1, z)
}

// Crafting window: 0 result, 1..9 grid, 10..36 main (inventory 9..35), 37..45 hotbar.
async function crafting(a, out) {
  await place(a, 'crafting_table', 2, 0)
  await a.use(2, 0, 0)
  await a.sync()
  out.craft_window = a.window()
  await a.left(10)
  await a.right(1)
  await a.right(4)
  await a.left(10)
  await a.sync()
  out.craft_sticks = a.contents()
  await a.shift(0)
  await a.sync()
  out.craft_shift_result = a.contents()
  await a.left(10)
  await a.drag(1, [1, 2, 3, 4, 6, 7, 8, 9])
  await a.left(10)
  await a.sync()
  out.craft_chest = a.contents()
  await a.left(0)
  await a.sync()
  out.craft_take = a.contents()
  await a.left(18)
  // mixed woods make the same chest
  await a.left(16)
  await a.drag(1, [1, 2])
  await a.left(16)
  await a.sync()
  out.craft_mixed = a.contents()
  await a.close()
  out.craft_closed = a.contents()
}

// Chest window: 0..26 chest, 27..53 main, 54..62 hotbar.
async function chest(a, out) {
  await place(a, 'chest', 0, 2)
  await a.use(0, 0, 2)
  await a.sync()
  out.chest_window = a.window()
  await a.shift(27 + 3)
  await a.shift(27 + 4)
  await a.left(27)
  await a.right(5)
  await a.right(6)
  await a.left(27)
  await a.sync()
  out.chest_moved = a.contents()
  await a.close()
  await a.use(0, 0, 2)
  await a.sync()
  out.chest_reopen = a.contents()
  await a.left(6)
  await a.double(6)
  await a.sync()
  out.chest_gather = a.contents()
  await a.left(6)
  await a.close()

  await place(a, 'chest', 1, 2)
  out.chest_left = a.block(0, 0, 2)
  out.chest_right = a.block(1, 0, 2)
  await a.use(1, 0, 2)
  await a.sync()
  out.double_window = a.window()
  out.double_contents = a.contents()
  // second half of the double chest is filled from the inventory
  await a.shift(54)
  await a.sync()
  out.double_shift = a.contents()
  await a.close()
}

async function breaking(a, bot, out) {
  bot.w.drops.clear()
  await a.dig(0, 0, 2)
  await sleep(600)
  const total = {}
  for (const d of bot.w.drops.values()) total[d.name] = (total[d.name] || 0) + d.n
  out.broken_drops = Object.fromEntries(Object.keys(total).sort().map((k) => [k, total[k]]))
  out.broken_partner = a.block(1, 0, 2)
  await a.use(1, 0, 2)
  await a.sync()
  out.broken_window = a.window()
  await a.close()
}

async function others(a, out) {
  const spots = [['barrel', -2, 2], ['hopper', -3, 0], ['dispenser', -2, -2], ['shulker_box', 0, -2], ['trapped_chest', 2, -2], ['ender_chest', 3, 2]]
  for (const [name, x, z] of spots) {
    await place(a, name, x, z)
    await a.use(x, 0, z)
    await a.sync()
    out[`${name}_window`] = a.window()
    await a.close()
  }
}

// Which spilled stacks of the broken box the player picks up is down to chance, also later when a placed block pushes one of them
// closer. So later scenarios move away from the spill and start from a fresh inventory.
const FRESH_GROUND = 20

async function restock(a) {
  await a.move(FRESH_GROUND)
  for (let slot = 9; slot <= 45; slot++) await a.give(slot, null, 0)
  await prepare(a)
}

// Furnace window: 0 input, 1 fuel, 2 output, 3..29 main, 30..38 hotbar.
async function furnace(a, bot, out) {
  await restock(a)
  await a.give(10, 'iron_ore', 3)
  await a.give(11, 'coal', 4)
  await place(a, 'furnace', -2, 0)
  await a.use(-2, 0, 0)
  await a.sync()
  out.furnace_window = a.window()
  await a.shift(3 + 1)
  const start = Date.now()
  await a.shift(3 + 2)
  await a.sync()
  out.furnace_loaded = a.contents()
  await sleep(1500)
  out.furnace_lit = a.block(-2, 0, 0)
  out.furnace_totals = { lit: bot.w.props[1], cook: bot.w.props[3] }
  const done = []
  for (let n = 1; n <= 3; n++) {
    while (Date.now() - start < 60000 && !(bot.w.slots[2] || '').startsWith(`iron_ingot*${n}`)) await sleep(50)
    done.push(Date.now() - start)
  }
  out.times = { first: done[0], second: done[1] - done[0], third: done[2] - done[1] }
  await a.sync()
  out.furnace_done = a.contents()
  await sleep(1000)
  out.furnace_still_lit = a.block(-2, 0, 0)
  await a.shift(2)
  await a.sync()
  out.furnace_taken = a.contents()
  await a.close()
}

// The comparator level of a chest, read off the wire behind it: directly, after taking out, and through a solid block.
async function comparator(a, out) {
  await a.command('setblock ~4 ~ ~3 chest')
  await a.command('setblock ~5 ~ ~3 comparator[facing=west]')
  await a.command('setblock ~6 ~ ~3 redstone_wire')
  for (let slot = 9; slot < 14; slot++) await a.give(slot, 'cobblestone', 64)
  await a.use(4, 0, 3)
  await a.sync()
  // Chest window: 27 slots of the chest, then the main inventory from slot 9 on.
  for (let k = 0; k < 5; k++) await a.shift(27 + k)
  await sleep(600)
  out.comparator_full = a.block(6, 0, 3)
  for (let k = 0; k < 3; k++) await a.shift(k)
  await sleep(600)
  out.comparator_less = a.block(6, 0, 3)
  await a.close()
  await a.command('setblock ~5 ~ ~3 stone')
  await a.command('setblock ~6 ~ ~3 comparator[facing=west]')
  await a.command('setblock ~7 ~ ~3 redstone_wire')
  await sleep(600)
  out.comparator_through_block = a.block(7, 0, 3)
}

module.exports = { prepare, crafting, chest, breaking, others, furnace, comparator }
