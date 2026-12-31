// SPDX-License-Identifier: MPL-2.0
// Brewing stand: brewing through, a hopper feeding it, and drinking the result.
'use strict'
const { setUp, open, inv, SPOTS } = require('./common.cjs')

// bottles, ingredient and fuel are the input slots; the window has no result slot
const slot = (n) => inv(4, n)
const BREW_TICKS = 400
const MARGIN_TICKS = 40
const DRINK_TICKS = 50
const HOTBAR = 36

async function see(a, bot, out, key) {
  await a.sync()
  out[key] = { ...a.contents(), brewing: bot.w.props[0] > 0, fuel: bot.w.props[1] }
}

async function brewThrough(a, bot, out, key) {
  await a.ticks(BREW_TICKS + MARGIN_TICKS)
  await see(a, bot, out, key)
}

async function fill(a, bot, out) {
  const water = { potion: 'water' }
  await setUp(a, 'brewing_stand', [
    [9, 'potion', 1, water], [10, 'potion', 1, water], [11, 'nether_wart', 1], [12, 'blaze_powder', 2], [13, 'sugar', 1], [14, 'gunpowder', 1], [15, 'dirt', 2],
  ])
  await open(a, 'brewing_stand')
  out.brew_window = a.window()
  for (const n of [9, 10, 12, 15]) await a.shift(slot(n))
  await see(a, bot, out, 'brew_loaded')
  await a.shift(slot(11))
  await a.ticks(5)
  await see(a, bot, out, 'brew_started')
  await brewThrough(a, bot, out, 'brew_awkward')
  await a.shift(slot(13))
  await brewThrough(a, bot, out, 'brew_swiftness')
  await a.shift(slot(14))
  await brewThrough(a, bot, out, 'brew_splash')
}

// A hopper on top feeds the ingredient slot.
async function hopper(a, bot, out) {
  const x = SPOTS.brewing_stand
  await a.close()
  await a.give(HOTBAR, 'hopper', 1)
  await a.give(HOTBAR + 1, 'redstone', 1)
  await a.hold(HOTBAR)
  await a.use(x, 0, -2)
  await a.use(x, 1, -2)
  await a.sync()
  await a.shift(5 + 27 + 1)
  await a.ticks(20)
  await a.close()
  await open(a, 'brewing_stand')
  await see(a, bot, out, 'brew_hopper_fed')
  await a.close()
}

async function drink(a, bot, out) {
  await a.command('gamemode survival')
  await a.give(HOTBAR, null)
  await a.command('gamemode creative')
  await a.give(HOTBAR, 'potion', 1, { potion: 'long_strength' })
  await a.command('gamemode survival')
  await a.hold(HOTBAR)
  bot.w.effects = []
  bot.wire.useItem(++bot.seq)
  await a.ticks(DRINK_TICKS)
  await a.sync()
  out.brew_drunk = { effects: bot.w.effects.slice(0, 1), slots: a.contents().slots.split(' ').filter((s) => s.startsWith(`${HOTBAR}:`)) }
}

async function brewing(a, bot, out) {
  await fill(a, bot, out)
  await hopper(a, bot, out)
  await drink(a, bot, out)
}

module.exports = { brewing }
