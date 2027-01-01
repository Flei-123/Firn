// SPDX-License-Identifier: MPL-2.0
// What a dispenser does with items that act instead of being thrown out.
'use strict'
const { AT, load, fire, left } = require('./dispenser.cjs')

const FRONT = AT - 1

async function flint(a, bot, out) {
  await load(a, 'flint_and_steel', 1)
  await fire(a)
  const lit = a.block(FRONT, 0, 0).split('[')[0]
  out.flint = { lit, left: await left(a) }
  await a.command(`setblock ~${FRONT} ~ ~ air`)
}

async function boneMeal(a, bot, out) {
  await load(a, 'bone_meal', 2)
  await a.command(`setblock ~${FRONT} ~-1 ~ farmland[moisture=7]`)
  await a.command(`setblock ~${FRONT} ~ ~ wheat`)
  await fire(a)
  const grown = !a.block(FRONT, 0, 0).includes('age=0')
  out.bone_meal = { grown, left: await left(a) }
  await a.command(`setblock ~${FRONT} ~ ~ air`)
  await a.command(`setblock ~${FRONT} ~-1 ~ grass_block`)
  // Nothing to feed: the meal stays.
  await load(a, 'bone_meal', 2)
  await fire(a)
  out.bone_meal_idle = await left(a)
}

async function bottle(a, bot, out) {
  await load(a, 'glass_bottle', 1)
  await a.command(`setblock ~${FRONT} ~-1 ~ water`)
  await a.command(`setblock ~${FRONT} ~ ~ water`)
  await fire(a)
  out.bottle = await left(a)
  await a.command(`setblock ~${FRONT} ~ ~ air`)
  await a.command(`setblock ~${FRONT} ~-1 ~ grass_block`)
}

async function egg(a, bot, out) {
  await load(a, 'pig_spawn_egg', 2)
  bot.seen = { spawned: new Map(), meta: new Map(), events: [] }
  await fire(a)
  out.egg = { pigs: [...bot.seen.spawned.values()].filter((t) => t === 'pig').length, left: await left(a) }
  await a.command('kill @e[type=!player]')
}

module.exports = { flint, boneMeal, bottle, egg }
