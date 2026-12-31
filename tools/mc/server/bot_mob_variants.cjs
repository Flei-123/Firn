'use strict'
// Husk and stray against their base species: sunlight, the hunger of a husk's hit and the slowness of a stray's arrow. Prints the
// measurements; check_mob_variants.cjs judges them.
const { run } = require('./mob_kit.cjs')

const HUNGER = 17
const SLOWNESS = 2

async function clear(bot) {
  await bot.cmd('kill @e[type=!player]', 600)
  await bot.cmd('effect clear MobBot')
}

async function sunlight(bot, facts) {
  await bot.cmd('time set noon')
  await clear(bot)
  const mobs = {}
  let z = -12
  for (const s of ['zombie', 'husk', 'skeleton', 'stray']) mobs[s] = await bot.summon(s, 8.5, bot.state.ground, (z += 5) + 0.5)
  await bot.ticks(200)
  facts.burns = Object.fromEntries(Object.entries(mobs).map(([s, e]) => [s, bot.events.some((v) => v.kind === 'burning' && v.id === e.id && v.value)]))
}

// The first status effect of this id the bot gets from `species`, or null.
async function attacked(bot, seen, species, effect, distance) {
  await clear(bot)
  // Resistance 5 takes all damage and still lets the hit effects through, so the bot outlives every attacker.
  await bot.cmd('effect give MobBot minecraft:resistance 1000 4')
  await bot.goto(0.5, 0.5)
  seen.length = 0
  await bot.summon(species, 0.5 + distance, bot.state.ground, 0.5)
  const got = await bot.until(() => seen.find((e) => e.effectId === effect), 300)
  return got ? got.duration : null
}

run(async (bot, facts) => {
  const seen = []
  bot.client.on('entity_effect', (d) => { if (d.entityId === bot.state.me) seen.push(d) })
  await bot.cmd('gamerule doMobSpawning false')
  await bot.cmd('gamerule doDaylightCycle false')
  await bot.cmd('difficulty normal')
  await sunlight(bot, facts)
  await bot.cmd('time set midnight')
  await bot.cmd('gamemode survival MobBot')
  facts.hunger = await attacked(bot, seen, 'husk', HUNGER, 2)
  facts.zombieHunger = await attacked(bot, seen, 'zombie', HUNGER, 2)
  facts.slowness = await attacked(bot, seen, 'stray', SLOWNESS, 8)
  await bot.cmd('gamemode creative MobBot')
  await clear(bot)
}, 240000)
