// SPDX-License-Identifier: MPL-2.0
// Right clicks on cauldrons, cakes and hives, and the dispenser at a full hive.
'use strict'
const { AT, HELD, load, fire, left } = require('./dispenser.cjs')

const Z = -2
const FRONT = AT - 1

const nameIn = (a, slot) => {
  const hit = a.contents().slots.split(' ').find((s) => s.startsWith(`${slot}:`))
  return hit ? hit.slice(hit.indexOf(':') + 1) : ''
}
const spawnedItems = (bot) => [...bot.seen.spawned.values()].filter((t) => t === 'item').length

async function prepare(a, bot, block, item, count, tag) {
  await a.command('gamemode creative')
  await a.command('kill @e[type=!player]')
  for (let slot = 9; slot <= 44; slot++) await a.give(slot, null)
  await a.command(`setblock ~ ~ ~${Z} air`)
  await a.command(`setblock ~ ~ ~${Z} ${block}`)
  if (item) await a.give(HELD, item, count, tag)
  await a.hold(HELD)
  await a.command('gamemode survival')
  bot.seen = { spawned: new Map(), meta: new Map(), events: [] }
}

async function click(a) {
  await a.use(0, 0, Z)
  await a.ticks(5)
  await a.sync()
  return a.block(0, 0, Z)
}

async function cauldron(a, bot, out) {
  await prepare(a, bot, 'cauldron', 'potion', 1, { potion: 'water' })
  const filled = { block: await click(a), hand: nameIn(a, HELD) }
  await a.command('gamemode creative')
  await a.give(HELD, 'glass_bottle', 1)
  await a.command('gamemode survival')
  const taken = { block: await click(a), hand: nameIn(a, HELD) }
  out.cauldron = { filled, taken }
}

async function candleCake(a, bot, out) {
  await prepare(a, bot, 'cake', 'red_candle', 1)
  const decorated = { block: await click(a), hand: nameIn(a, HELD) }
  // A hungry player takes a bite and the candle is left over.
  // Peaceful refills the food bar at once.
  await a.command('difficulty easy')
  await a.command('effect give @s hunger 5 255')
  await a.ticks(110)
  const eaten = await click(a)
  out.candle_cake = { decorated, eaten, candles: spawnedItems(bot) }
  await a.command('difficulty peaceful')
}

async function hive(a, bot, out) {
  await prepare(a, bot, 'beehive[honey_level=5]', 'shears', 1)
  const sheared = { block: await click(a), hand: nameIn(a, HELD), drops: spawnedItems(bot) > 0 }
  await prepare(a, bot, 'bee_nest[honey_level=5]', 'glass_bottle', 1)
  out.hive = { sheared, bottled: { block: await click(a), hand: nameIn(a, HELD) } }
  await a.command(`setblock ~ ~ ~${Z} air`)
}

async function hiveDispenser(a, bot, out) {
  out.hive_dispenser = {}
  for (const item of ['shears', 'glass_bottle']) {
    await load(a, item, 1)
    await a.command(`setblock ~${FRONT} ~ ~ beehive[honey_level=5]`)
    await fire(a)
    const block = a.block(FRONT, 0, 0)
    out.hive_dispenser[item] = { block, left: await left(a) }
    await a.command(`setblock ~${FRONT} ~ ~ air`)
    await a.command('kill @e[type=!player]')
  }
}

module.exports = { cauldron, candleCake, hive, hiveDispenser }
