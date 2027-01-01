// SPDX-License-Identifier: MPL-2.0
// Splash and lingering potions and tipped arrows: what reaches the player and what the client is told.
'use strict'
const { HELD, load, fire } = require('./dispenser.cjs')

const FLIGHT_TICKS = 40
const CLOUD_TICKS = 30
const LOOK_DOWN = 90
// A splash next to the feet keeps at least two thirds of the 3600 ticks; how much exactly depends on the spread.
const SPLASH_AT_LEAST = 2400

const seen = (bot) => bot.seen
const reset = (bot) => {
  bot.w.effects = []
  bot.seen = { spawned: new Map(), meta: new Map(), events: [] }
}
const spawnedOf = (bot, type) => [...seen(bot).spawned].filter(([, t]) => t === type).map(([id]) => id)
const metaOf = (bot, type, key) => spawnedOf(bot, type).map((id) => (seen(bot).meta.get(id) || {})[key])[0]
const splashEvents = (bot) => seen(bot).events.filter(([id]) => id === 2002 || id === 2007)
const effects = (bot) => (bot.w.effects || []).map(([id, amp, ticks]) => [id, amp, ticks])

async function clean(a, bot) {
  await a.command('gamemode creative')
  await a.command('kill @e[type=!player]')
  await a.command('effect clear @s')
  reset(bot)
}

async function thrown(a, bot, out) {
  await clean(a, bot)
  await a.give(HELD, 'splash_potion', 1, { potion: 'swiftness' })
  await a.hold(HELD)
  bot.c.write('look', { yaw: 0, pitch: LOOK_DOWN, onGround: true })
  await a.settle()
  bot.wire.useItem(++bot.seq)
  await a.ticks(FLIGHT_TICKS)
  const got = effects(bot)
  out.thrown = {
    type: spawnedOf(bot, 'potion').length,
    effect: got.map(([id, amp, ticks]) => [id, amp, ticks >= SPLASH_AT_LEAST && ticks <= 3600]),
    events: splashEvents(bot),
  }
  bot.c.write('look', { yaw: 0, pitch: 0, onGround: true })
}

async function lingering(a, bot, out) {
  await clean(a, bot)
  await load(a, 'lingering_potion', 1, { potion: 'swiftness' })
  reset(bot)
  await fire(a)
  await a.ticks(CLOUD_TICKS)
  out.lingering = {
    cloud: spawnedOf(bot, 'area_effect_cloud').length,
    color: metaOf(bot, 'area_effect_cloud', 9),
    effect: effects(bot).slice(0, 1),
    events: splashEvents(bot),
  }
}

async function tipped(a, bot, out) {
  await clean(a, bot)
  await load(a, 'tipped_arrow', 1, { potion: 'swiftness' })
  await a.command('gamemode survival')
  reset(bot)
  await fire(a)
  out.tipped = { color: metaOf(bot, 'arrow', 10), effect: effects(bot) }
}

// Water that breaks on a wall puts out the fire in front of it. The wall also keeps the bot out of the way.
async function water(a, bot, out) {
  await clean(a, bot)
  await load(a, 'splash_potion', 1, { potion: 'water' })
  await a.command('fill ~1 ~ ~ ~1 ~1 ~ stone')
  await a.command('setblock ~2 ~-1 ~ netherrack')
  await a.command('setblock ~2 ~ ~ fire')
  reset(bot)
  const before = a.block(2, 0, 0).split('[')[0]
  await fire(a)
  out.water = { before, after: a.block(2, 0, 0).split('[')[0], events: splashEvents(bot) }
  await a.command('fill ~1 ~ ~ ~2 ~1 ~ air')
  await a.command('setblock ~2 ~-1 ~ grass_block')
}

module.exports = { thrown, lingering, tipped, water }
