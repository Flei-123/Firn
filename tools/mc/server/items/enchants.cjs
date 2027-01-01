// SPDX-License-Identifier: MPL-2.0
// Enchantments seen from outside: bow, fire aspect, mending, curse of vanishing. Each case has its plain counterpart.
'use strict'
const { HELD } = require('./dispenser.cjs')

const ARROWS = 10
const TARGET_Z = 3
// A short draw: slow enough that the damage does not sit on a rounding edge.
const DRAW_TICKS = 10
const AIM_DOWN = 15
// What `target` takes: the command settles for four ticks and waits two more.
const SUMMON_TICKS = 6
const RELEASE_USE_ITEM = 5
const META_FLAGS = 0
const META_HEALTH = 9
const ON_FIRE = 1
const ORB_TICKS = 120
const WORN = 100

async function clean(a, bot) {
  await a.command('gamemode creative')
  await a.command('kill @e[type=!player]')
  await a.command('gamerule doMobSpawning false')
  for (let slot = 9; slot <= 44; slot++) await a.give(slot, null)
  bot.seen = { spawned: new Map(), meta: new Map(), events: [] }
}

// Summoned as late as possible: a pig that has had time to wander walks out of the line of fire.
async function target(a, bot) {
  await a.command(`summon pig ~ ~ ~${TARGET_Z}`)
  await a.ticks(2)
  return [...bot.seen.spawned].filter(([, t]) => t === 'pig').map(([id]) => id)[0]
}

function condition(bot, id) {
  const meta = bot.seen.meta.get(id) || {}
  return { health: meta[META_HEALTH], burning: ((meta[META_FLAGS] || 0) & ON_FIRE) !== 0 }
}

const countOf = (a, slot) => {
  const hit = a.contents().slots.split(' ').find((s) => s.startsWith(`${slot}:`))
  return hit ? hit.slice(hit.indexOf(':') + 1) : ''
}

async function shootPig(a, bot, enchantments) {
  await clean(a, bot)
  await a.give(HELD, 'bow', 1, { enchantments })
  await a.give(9, 'arrow', ARROWS)
  await a.hold(HELD)
  await a.command('gamemode survival')
  bot.c.write('look', { yaw: 0, pitch: AIM_DOWN, onGround: true })
  bot.wire.useItem(++bot.seq)
  await a.ticks(DRAW_TICKS - SUMMON_TICKS)
  const pig = await target(a, bot)
  bot.wire.dig({ x: 0, y: 0, z: 0 }, ++bot.seq, RELEASE_USE_ITEM)
  await a.ticks(8)
  await a.sync()
  bot.c.write('look', { yaw: 0, pitch: 0, onGround: true })
  return { ...condition(bot, pig), arrows: countOf(a, 9).split('{')[0] }
}

async function bow(a, bot, out) {
  out.bow_plain = await shootPig(a, bot, [])
  out.bow_power = await shootPig(a, bot, [['power', 5]])
  out.bow_flame = await shootPig(a, bot, [['flame', 1]])
  out.bow_infinity = await shootPig(a, bot, [['infinity', 1]])
}

async function swingAtPig(a, bot, enchantments) {
  await clean(a, bot)
  await a.give(HELD, 'wooden_sword', 1, { enchantments })
  await a.hold(HELD)
  await a.command('gamemode survival')
  // Long enough for the swing to recharge.
  await a.ticks(20)
  const pig = await target(a, bot)
  bot.c.write('use_entity', { target: pig, mouse: 1, sneaking: false })
  await a.ticks(5)
  return condition(bot, pig).burning
}

async function fireAspect(a, bot, out) {
  out.sword = { plain: await swingAtPig(a, bot, []), fire_aspect: await swingAtPig(a, bot, [['fire_aspect', 2]]) }
}

// A spawner gives 15 to 43 experience: all of it goes into the worn pickaxe, two points each.
async function mineSpawner(a, bot, enchantments) {
  await clean(a, bot)
  await a.command('experience set @s 0 points')
  await a.give(HELD, 'diamond_pickaxe', 1, { damage: WORN, enchantments })
  await a.hold(HELD)
  await a.command('setblock ~ ~ ~1 spawner')
  await a.command('gamemode survival')
  await a.mine(0, 0, 1, 2500)
  await a.ticks(ORB_TICKS)
  await a.sync()
  const damage = Number((countOf(a, HELD).match(/"Damage":(\d+)/) || [0, 0])[1])
  return { repaired: damage < WORN - 20, kept_experience: (bot.w.xpTotal || 0) > 0 }
}

async function mending(a, bot, out) {
  out.mending = await mineSpawner(a, bot, [['mending', 1]])
  out.no_mending = await mineSpawner(a, bot, [])
}

async function vanishing(a, bot, out) {
  await clean(a, bot)
  await a.command('gamerule doImmediateRespawn true')
  await a.give(HELD, 'stick', 1, { enchantments: [['vanishing_curse', 1]] })
  await a.give(HELD + 1, 'stone', 1)
  await a.command('gamemode survival')
  bot.seen.spawned.clear()
  await a.command('kill @s')
  await a.ticks(20)
  out.vanishing = { dropped_items: [...bot.seen.spawned.values()].filter((t) => t === 'item').length }
}

module.exports = { bow, fireAspect, mending, vanishing }
