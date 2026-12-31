'use strict'
// Hunger, eating and status effects: draining, meals (finished, let go, switched away), natural healing, starving and what effects do.
const { run, NAME } = require('./vitals_bot.cjs')

const HOTBAR = 36
const MEAL_MS = 2200

const effect = (b, name, seconds, amplifier = 0) => b.cmd(`effect give ${NAME} minecraft:${name} ${seconds} ${amplifier}`, 50)

async function hands(b, items) {
  await b.cmd('gamemode creative')
  for (let slot = 0; slot < items.length; slot++) await b.give(HOTBAR + slot, items[slot][0], items[slot][1])
  await b.cmd('gamemode survival', 800)
  await b.held(0)
}

// Takes a known amount of food away: hunger 256 costs 1.28 exhaustion per tick.
async function starveFor(b, seconds) {
  await effect(b, 'hunger', seconds, 255)
  await b.sleep(seconds * 1000 + 1200)
}

async function meals(b) {
  await hands(b, [['bread', 3], ['apple', 1]])
  await b.mark('drain')
  await starveFor(b, 2)
  await b.mark('bread')
  await b.useItem()
  await b.sleep(MEAL_MS)
  await b.mark('let go')
  await b.useItem()
  await b.sleep(600)
  await b.releaseItem()
  await b.sleep(1600)
  await b.mark('switched away')
  await b.useItem()
  await b.sleep(600)
  await b.held(1)
  await b.sleep(1600)
  await b.reset()
}

async function special(b) {
  await hands(b, [['golden_apple', 1], ['milk_bucket', 1]])
  await b.mark('golden apple')
  await b.useItem()
  await b.sleep(MEAL_MS)
  await b.mark('milk')
  await b.held(1)
  await b.useItem()
  await b.sleep(MEAL_MS)
  await b.reset()
}

// One effect per section, waited out so its end shows too.
async function timed(b, name, seconds, amplifier, hurtFirst = 0) {
  if (hurtFirst) await b.cmd(`damage ${NAME} ${hurtFirst}`, 700)
  await b.mark(name)
  await effect(b, name, seconds, amplifier)
  await b.sleep(seconds * 1000 + 800)
  await b.reset()
}

async function instant(b) {
  await b.mark('instant')
  await effect(b, 'instant_damage', 1)
  await b.sleep(1200)
  await effect(b, 'instant_health', 1)
  await b.sleep(800)
  await b.reset()
}

async function shielded(b, name, amplifier, hit) {
  await effect(b, name, 30, amplifier)
  await b.sleep(400)
  await b.mark(`${name} hit`)
  await b.cmd(`damage ${NAME} ${hit}`, 900)
  await b.cmd(`effect clear ${NAME}`, 600)
  await b.reset()
}

async function speeds(b) {
  b.watch('watchSpeed', true)
  await b.mark('speed')
  await effect(b, 'speed', 2, 1)
  await b.sleep(2800)
  await b.mark('slowness')
  await effect(b, 'slowness', 2, 0)
  await b.sleep(2800)
  b.watch('watchSpeed', false)
  await b.reset()
}

async function healing(b) {
  await b.cmd('gamerule naturalRegeneration true')
  await b.cmd(`damage ${NAME} 5`, 100)
  await b.mark('fast heal')
  await b.sleep(4000)
  await b.reset()
}

async function starving(b) {
  await b.cmd('gamerule naturalRegeneration false')
  await b.mark('starve')
  await effect(b, 'hunger', 6, 255)
  await b.sleep(10000)
  await b.reset()
}

run(async (b) => {
  b.watch('settle', true)
  await b.cmd('gamerule naturalRegeneration false')
  await b.reset()
  await meals(b)
  await special(b)
  await timed(b, 'poison', 5, 1)
  await timed(b, 'wither', 5, 0)
  await timed(b, 'regeneration', 6, 0, 6)
  await instant(b)
  await shielded(b, 'absorption', 0, 6)
  await shielded(b, 'resistance', 1, 10)
  await speeds(b)
  await healing(b)
  await starving(b)
}, 360000)
