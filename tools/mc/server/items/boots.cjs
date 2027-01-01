// SPDX-License-Identifier: MPL-2.0
// Curse of binding, soul speed and frost walker: what the client is told and what stays where it is.
'use strict'

// Player window: 8 is the boots slot, 9 the first inventory slot.
const BOOTS = 8
const SOUL_SPEED_ID = '87f46a96-686f-4796-b035-22e16ee9e038'
const POOL = 6

const enchanted = (name, level) => ({ enchantments: [[name, level]] })

async function clear(a) {
  await a.command('gamemode creative')
  for (let slot = 5; slot <= 44; slot++) await a.give(slot, null)
}

async function binding(a, bot, out) {
  await clear(a)
  await a.give(BOOTS, 'iron_boots', 1, enchanted('binding_curse', 1))
  await a.command('gamemode survival')
  await a.sync()
  await a.left(BOOTS)
  await a.sync()
  const clicked = a.contents()
  await a.shift(BOOTS)
  await a.sync()
  out.binding = { clicked, shifted: a.contents() }
  await clear(a)
}

// Steps onto a position given relative to the start, the way a walking client reports it.
async function step(a, bot, dx, dy, dz) {
  bot.c.write('position', { x: bot.base.x + dx + 0.5, y: bot.base.y + dy, z: bot.base.z + dz + 0.5, onGround: true })
  await a.ticks(5)
}

async function soulSpeed(a, bot, out) {
  const boosts = []
  bot.c.on('entity_update_attributes', (d) => {
    for (const p of d.properties) {
      const m = p.modifiers.find((x) => String(x.uuid) === SOUL_SPEED_ID)
      if (p.name.endsWith('movement_speed')) boosts.push(m ? `${m.amount.toFixed(5)}/${m.operation}` : 'none')
    }
  })
  await clear(a)
  await a.give(BOOTS, 'iron_boots', 1, enchanted('soul_speed', 2))
  await a.command('gamemode survival')
  await a.command('setblock ~1 ~-1 ~ soul_soil')
  await step(a, bot, 0, 0, 0)
  boosts.length = 0
  await step(a, bot, 1, 0, 0)
  const on = boosts.splice(0).pop()
  await step(a, bot, 0, 0, 0)
  out.soulSpeed = { on, off: boosts.splice(0).pop() }
  await a.command('setblock ~1 ~-1 ~ grass_block')
  await clear(a)
}

async function frostWalker(a, bot, out) {
  await clear(a)
  await a.command(`fill ~2 ~-1 ~-1 ~${POOL} ~-1 ~1 water`)
  await a.give(BOOTS, 'iron_boots', 1, enchanted('frost_walker', 1))
  await a.command('gamemode survival')
  await step(a, bot, 0, 0, 0)
  await step(a, bot, 1, 0, 0)
  const row = [2, 3, 4, 5, 6].map((x) => a.block(x, -1, 0).replace(/age=\d/, 'age'))
  await step(a, bot, 0, 0, 0)
  out.frostWalker = row
  await a.command(`fill ~2 ~-1 ~-1 ~${POOL} ~-1 ~1 grass_block`)
  await clear(a)
}

module.exports = { binding, soulSpeed, frostWalker }
