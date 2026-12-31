// SPDX-License-Identifier: MPL-2.0
// Beacon: payment, pyramid levels, the effects it gives and a roof above it.
'use strict'

const HOTBAR = 36
const PAYMENT = 36
// one more than the 80 tick interval of the block
const INTERVAL = 100
const X = -3
const Z = 2
const SPEED = 1
const HASTE = 3
const REGENERATION = 10
const NAUSEA = 9

const inv = (slot) => 1 + slot - 9
const distinct = (list) => [...new Set(list.map((e) => JSON.stringify(e)))].sort()

async function level(a, n) {
  await a.command(`fill ~${X - n} ~-${n} ~${Z - n} ~${X + n} ~-${n} ~${Z + n} iron_block`)
}

async function see(a, bot, out, key) {
  bot.w.effects = []
  await a.ticks(INTERVAL)
  await a.sync()
  const c = a.contents()
  out[key] = { ...c, props: [0, 1, 2].map((i) => bot.w.props[i]), effects: distinct(bot.w.effects) }
}

async function pay(a, bot, item, primary, secondary) {
  await a.give(9, item, 1)
  await a.shift(inv(9))
  bot.wire.beacon(primary, secondary)
  await a.settle()
}

async function open(a) {
  await a.use(X, 0, Z)
  await a.sync()
}

async function beacon(a, bot, out) {
  await a.command('gamemode creative')
  for (let slot = 9; slot <= 44; slot++) await a.give(slot, null)
  await a.command(`setblock ~${X} ~ ~${Z} beacon`)
  await a.command('gamemode survival')
  await a.command('effect clear @s')
  await open(a)
  out.beacon_window = a.window()
  await see(a, bot, out, 'beacon_bare')
  await level(a, 1)
  await see(a, bot, out, 'beacon_one_level')
  await a.command('gamemode creative')
  await a.give(9, 'dirt', 1)
  await a.shift(inv(9))
  bot.wire.beacon(SPEED, undefined)
  await see(a, bot, out, 'beacon_wrong_payment')
  await a.give(10, 'iron_ingot', 3)
  // a stack cannot be shift-clicked into the payment slot, it only hops to the hotbar
  await a.shift(inv(10))
  await see(a, bot, out, 'beacon_stack_payment')
  await a.left(inv(37))
  await a.right(0)
  await a.left(inv(37))
  bot.wire.beacon(SPEED, undefined)
  await see(a, bot, out, 'beacon_speed')
  for (const n of [2, 3, 4]) await level(a, n)
  await a.give(11, 'emerald', 1)
  await a.shift(inv(11))
  bot.wire.beacon(SPEED, SPEED)
  await see(a, bot, out, 'beacon_speed_two')
  await a.give(12, 'diamond', 1)
  await a.shift(inv(12))
  bot.wire.beacon(HASTE, REGENERATION)
  await see(a, bot, out, 'beacon_haste_regeneration')
  await a.give(13, 'gold_ingot', 1)
  await a.shift(inv(13))
  bot.wire.beacon(NAUSEA, undefined)
  await see(a, bot, out, 'beacon_invalid')
  bot.wire.beacon(SPEED, undefined)
  await a.settle()
  await a.command('effect clear @s')
  await a.command(`setblock ~${X} ~3 ~${Z} stone`)
  await see(a, bot, out, 'beacon_covered')
  await a.close()
  await a.command(`fill ~${X} ~ ~${Z} ~${X} ~3 ~${Z} air`)
  await a.command('effect clear @s')
}

module.exports = { beacon }
