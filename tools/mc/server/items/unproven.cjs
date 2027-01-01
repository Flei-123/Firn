// SPDX-License-Identifier: MPL-2.0
// Potion and enchantment behaviour without a case elsewhere: spectral arrow, thrown lingering potion, a cloud over time, respiration.
'use strict'
const { HELD, load, fire } = require('./dispenser.cjs')

const LOOK_DOWN = 90
const FLIGHT_TICKS = 40
const GLOWING = 24
const CLOUD_RADIUS = 8
// A cloud lives half a minute after half a second of waiting.
const CLOUD_LIFE_TICKS = 700
const DIVE_TICKS = 120
const META_AIR = 1
const FULL_AIR = 300
const HELMET = 5
// Even the strongest helmet may lose a unit or two by chance; bare lungs lose about one per tick.
const LOST_CLEARLY = 20
const NEVER_LOSES_AIR = 255

const ids = (bot, type) => [...bot.seen.spawned].filter(([, t]) => t === type).map(([id]) => id)
const meta = (bot, id, key) => (bot.seen.meta.get(id) || {})[key]

async function clean(a, bot) {
  await a.command('gamemode creative')
  await a.command('kill @e[type=!player]')
  await a.command('effect clear @s')
  for (let slot = 5; slot <= 44; slot++) await a.give(slot, null)
  bot.w.effects = []
  bot.seen = { spawned: new Map(), meta: new Map(), events: [] }
}

async function spectral(a, bot, out) {
  await clean(a, bot)
  await load(a, 'spectral_arrow', 1)
  await a.command('gamemode survival')
  bot.w.effects = []
  await fire(a)
  out.spectral = { glowing: bot.w.effects.filter(([id]) => id === GLOWING).map(([, amp, ticks]) => [amp, ticks]) }
}

// A cloud thrown at the own feet: it appears, reaches the thrower, gets smaller and goes away.
async function thrownCloud(a, bot, out) {
  await clean(a, bot)
  let gone = []
  bot.c.on('entity_destroy', (d) => gone.push(...d.entityIds))
  await a.give(HELD, 'lingering_potion', 1, { potion: 'swiftness' })
  await a.hold(HELD)
  await a.command('gamemode survival')
  bot.c.write('look', { yaw: 0, pitch: LOOK_DOWN, onGround: true })
  await a.settle()
  bot.wire.useItem(++bot.seq)
  await a.ticks(FLIGHT_TICKS)
  const [cloud] = ids(bot, 'area_effect_cloud')
  const early = meta(bot, cloud, CLOUD_RADIUS)
  const effect = bot.w.effects.slice(0, 1).map(([id, amp, ticks]) => [id, amp, ticks])
  await a.ticks(FLIGHT_TICKS)
  const later = meta(bot, cloud, CLOUD_RADIUS)
  await a.ticks(CLOUD_LIFE_TICKS)
  out.thrownCloud = { appeared: cloud !== undefined, effect, shrinks: later < early, gone: gone.includes(cloud) }
  bot.c.write('look', { yaw: 0, pitch: 0, onGround: true })
}

async function dive(a, bot, helmet) {
  await clean(a, bot)
  await a.give(HELMET, 'iron_helmet', 1, helmet)
  await a.command('setblock ~ ~1 ~ water')
  await a.command('gamemode survival')
  let air = FULL_AIR
  const own = (d) => {
    for (const m of d.metadata) if (d.entityId === bot.self && m.key === META_AIR) air = m.value
  }
  bot.c.on('entity_metadata', own)
  await a.ticks(DIVE_TICKS)
  bot.c.removeListener('entity_metadata', own)
  await a.command('gamemode creative')
  await a.command('setblock ~ ~1 ~ air')
  return air < FULL_AIR - LOST_CLEARLY
}

async function respiration(a, bot, out) {
  out.respiration = { bare: await dive(a, bot, undefined), helmet: await dive(a, bot, { enchantments: [['respiration', NEVER_LOSES_AIR]] }) }
}

module.exports = { spectral, thrownCloud, respiration }
