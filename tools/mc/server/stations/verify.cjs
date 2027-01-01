// SPDX-License-Identifier: MPL-2.0
// Effects in the world of the work blocks: shelf power, anvil wear, grindstone experience, sides of the brewing stand.
'use strict'
const { setUp, open, inv, SPOTS } = require('./common.cjs')

const HOTBAR = 36
const FULL_SHELF_COST = 30
const BARE_TABLE_COST = 8
const WEAR_USES = 100
const GRIND_MIN = 11
const GRIND_MAX = 21
const ORB_TICKS = 140
const ORB_LIMIT_TICKS = 840
const DRINK_TICKS = 50

const eventsOf = (bot, ids) => ids.filter((id) => (bot.w.worldEvents || []).includes(id))

// Puts the item on the table anew, which makes the offers look at the shelves again.
async function thirdCost(a, bot) {
  await a.shift(0)
  await a.shift(2)
  await a.sync()
  return bot.w.props[2]
}

async function bookshelves(a, bot, out) {
  await a.command('gamemode creative')
  for (let slot = 9; slot <= 44; slot++) await a.give(slot, null)
  await a.command('fill ~1 ~ ~-5 ~5 ~1 ~-1 air')
  await a.command('fill ~1 ~ ~-5 ~5 ~ ~-1 bookshelf')
  await a.command('fill ~2 ~ ~-4 ~4 ~ ~-2 air')
  await a.command('setblock ~1 ~ ~-3 air')
  await a.command('setblock ~3 ~ ~-3 enchanting_table')
  await a.give(9, 'iron_sword', 1)
  await a.give(10, 'lapis_lazuli', 3)
  await a.use(3, 0, -3)
  await a.sync()
  await a.shift(2 + 9 - 9)
  await a.shift(2 + 10 - 9)
  await a.sync()
  const full = bot.w.props[2]
  await a.command('fill ~2 ~ ~-4 ~4 ~ ~-4 stone')
  await a.command('fill ~2 ~ ~-2 ~4 ~ ~-2 stone')
  await a.command('setblock ~2 ~ ~-3 stone')
  await a.command('setblock ~4 ~ ~-3 stone')
  const blocked = await thirdCost(a, bot)
  out.shelves = { full: full === FULL_SHELF_COST, blocked: blocked > 0 && blocked <= BARE_TABLE_COST }
  await a.close()
  await a.command('fill ~1 ~ ~-5 ~5 ~1 ~-1 air')
}

async function anvilWear(a, bot, out) {
  await setUp(a, 'anvil', [[9, 'stick', 1]])
  await a.command('gamemode survival')
  await a.command('experience set @s 500 levels')
  await open(a, 'anvil')
  bot.w.worldEvents = []
  await a.shift(inv(2, 9))
  const states = []
  for (let i = 0; i < WEAR_USES && !states.includes('air'); i++) {
    bot.wire.rename(i % 2 ? 'left' : 'right')
    await a.settle()
    await a.left(2)
    await a.left(0)
    const name = String(a.block(SPOTS.anvil, 0, -2)).split('[')[0]
    // vanilla does not echo the untouched anvil
    if (name !== 'undefined' && name !== 'anvil' && states[states.length - 1] !== name) states.push(name)
  }
  out.anvil_wear = { states, events: eventsOf(bot, [1029, 1030]) }
  await a.close()
}

async function grindstoneXp(a, bot, out) {
  await setUp(a, 'grindstone', [[9, 'iron_pickaxe', 1, { enchantments: [['efficiency', 3]] }]])
  await a.command('gamemode survival')
  await open(a, 'grindstone')
  // orbs of the earlier grindstone cases may still lie here
  await a.command('kill @e[type=experience_orb]')
  bot.w.worldEvents = []
  await a.shift(inv(2, 9))
  const before = bot.w.xpTotal || 0
  await a.shift(2)
  await a.close()
  // the orbs roll about before the player picks them up, so wait for the amount and not for a time
  const gainedNow = () => (bot.w.xpTotal || 0) - before
  for (let waited = 0; waited < ORB_LIMIT_TICKS && gainedNow() < GRIND_MIN; waited += ORB_TICKS) await a.ticks(ORB_TICKS)
  await a.sync()
  const gained = gainedNow()
  if (gained < GRIND_MIN || gained > GRIND_MAX) console.error(`grindstone experience: ${gained}`)
  out.grind_experience = { inRange: gained >= GRIND_MIN && gained <= GRIND_MAX, events: eventsOf(bot, [1042]) }
}

// A hopper below takes the bottles but never the blaze powder; a comparator beside reads the stand.
async function brewingSides(a, bot, out) {
  const x = SPOTS.brewing_stand
  await a.command('gamemode creative')
  for (let slot = 9; slot <= 44; slot++) await a.give(slot, null)
  await a.command(`setblock ~${x} ~ ~-2 brewing_stand`)
  await a.command(`setblock ~${x + 2} ~ ~-2 redstone_wire`)
  await a.command(`setblock ~${x + 1} ~ ~-2 comparator[facing=west]`)
  for (const [slot, name, count, tag] of [[9, 'potion', 1, { potion: 'water' }], [10, 'blaze_powder', 2]]) await a.give(slot, name, count, tag)
  await a.use(x, 0, -2)
  await a.sync()
  await a.shift(inv(4, 9))
  await a.shift(inv(4, 10))
  await a.ticks(10)
  await a.sync()
  out.brew_comparator = String(a.block(x + 2, 0, -2)).match(/power=(\d+)/)?.[1]
  await a.command(`setblock ~${x} ~-1 ~-2 hopper`)
  await a.ticks(60)
  await a.sync()
  out.brew_below = { slots: a.contents().slots, fuel: bot.w.props[1] }
  await a.close()
  await a.command(`setblock ~${x} ~-1 ~-2 grass_block`)
  await a.command(`fill ~${x} ~ ~-2 ~${x + 2} ~ ~-2 air`)
}

async function drinkOne(a, bot, potion) {
  await a.command('gamemode creative')
  await a.give(HOTBAR, 'potion', 1, { potion })
  await a.command('gamemode survival')
  await a.hold(HOTBAR)
  bot.wire.useItem(++bot.seq)
  await a.ticks(DRINK_TICKS)
  await a.sync()
  return bot.w.health
}

async function instantPotions(a, bot, out) {
  await a.command('gamerule naturalRegeneration false')
  const hurt = await drinkOne(a, bot, 'harming')
  const healed = await drinkOne(a, bot, 'healing')
  out.instant = { hurt, healed }
  await a.command('gamerule naturalRegeneration true')
}

module.exports = { bookshelves, anvilWear, grindstoneXp, brewingSides, instantPotions }
