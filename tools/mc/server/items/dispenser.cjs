// SPDX-License-Identifier: MPL-2.0
// A dispenser two to three blocks east of the bot, pointing at it: stocking it and firing it once.
'use strict'

const AT = 3
const HELD = 36
const SHOT_TICKS = 30
const DISPENSER_SLOTS = 9

// Empties the inventory and puts a fresh dispenser with one stack in it next to the bot.
async function load(a, item, count, tag) {
  await a.command('gamemode creative')
  await a.command(`setblock ~${AT} ~ ~ air`)
  await a.command(`setblock ~${AT} ~ ~ dispenser[facing=west]`)
  for (let slot = 9; slot <= 44; slot++) await a.give(slot, null)
  await a.give(HELD, item, count, tag)
  await a.use(AT, 0, 0)
  await a.sync()
  await a.shift(HELD)
  await a.close()
}

async function fire(a) {
  await a.command(`setblock ~${AT + 1} ~ ~ redstone_block`)
  await a.ticks(SHOT_TICKS)
  await a.command(`setblock ~${AT + 1} ~ ~ air`)
}

async function left(a) {
  await a.use(AT, 0, 0)
  await a.sync()
  const slots = a.contents().slots.split(' ').filter((s) => s && parseInt(s, 10) < DISPENSER_SLOTS)
  await a.close()
  return slots.map((s) => s.replace(/^\d+:/, '')).join(' ')
}

module.exports = { AT, HELD, load, fire, left }
