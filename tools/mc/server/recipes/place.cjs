// SPDX-License-Identifier: MPL-2.0
// A click on a recipe of the book: what lands in the grid of the inventory, a crafting table and a furnace.
'use strict'

const MAIN = 9
const LAST = 44
const TABLE_Z = -2
const PACKET_TICKS = 5

async function clear(a) {
  for (let slot = 1; slot <= LAST; slot++) await a.give(slot, null)
  await a.ticks(2)
}

async function request(a, bot, id, makeAll) {
  bot.c.write('craft_recipe_request', { windowId: bot.w.id, recipe: `minecraft:${id}`, makeAll })
  await a.ticks(PACKET_TICKS)
  await a.sync()
}

async function record(a, bot, out, name, id, makeAll) {
  await request(a, bot, id, makeAll)
  out[name] = `${a.contents().slots} | ghost ${bot.book.ghosts.splice(0).join(';')}`
}

async function fill(a, stock) {
  await clear(a)
  for (const [i, [item, count]] of stock.entries()) await a.give(MAIN + i, item, count)
  await a.ticks(PACKET_TICKS)
}

async function placeInInventory(a, bot, out) {
  await fill(a, [['oak_planks', 7], ['birch_planks', 2], ['oak_log', 3]])
  await record(a, bot, out, 'inv stick', 'stick', false)
  await record(a, bot, out, 'inv stick again', 'stick', false)
  await record(a, bot, out, 'inv stick all', 'stick', true)
  await record(a, bot, out, 'inv planks over sticks', 'oak_planks', false)
  await record(a, bot, out, 'inv table', 'crafting_table', false)
  await record(a, bot, out, 'inv missing', 'oak_boat', false)
  await record(a, bot, out, 'inv unknown', 'beacon', false)
}

async function placeInTable(a, bot, out) {
  await a.command(`setblock ~ ~ ~${TABLE_Z} crafting_table`)
  await fill(a, [['oak_planks', 20], ['wheat', 9], ['stick', 8], ['cobblestone', 12]])
  await a.use(0, 0, TABLE_Z)
  await record(a, bot, out, 'table pickaxe', 'stone_pickaxe', false)
  await record(a, bot, out, 'table chest', 'chest', false)
  await record(a, bot, out, 'table chest all', 'chest', true)
  await record(a, bot, out, 'table bread', 'bread', true)
  await record(a, bot, out, 'table stick', 'stick', false)
  await a.left(0)
  await a.left(LAST)
  out['table crafted'] = a.contents().slots
  await a.close()
  await a.command(`setblock ~ ~ ~${TABLE_Z} air`)
}

async function placeInFurnace(a, bot, out) {
  await a.command(`setblock ~ ~ ~${TABLE_Z} furnace`)
  await fill(a, [['raw_iron', 5], ['cobblestone', 4]])
  await a.use(0, 0, TABLE_Z)
  await record(a, bot, out, 'furnace iron', 'iron_ingot_from_smelting_raw_iron', false)
  await record(a, bot, out, 'furnace iron again', 'iron_ingot_from_smelting_raw_iron', false)
  await record(a, bot, out, 'furnace stone', 'stone', true)
  await a.close()
  await a.command(`setblock ~ ~ ~${TABLE_Z} air`)
}

module.exports = { placeInInventory, placeInTable, placeInFurnace }
