'use strict'
// Natural spawning on a flat world: what appears at noon, at night and on lit ground, what the rules switch off, the animals
// of the day and who vanishes when the player walks away. Prints the measurements; check_mob_spawn.cjs judges them.
const { run } = require('./mob_kit.cjs')

const GROUND = -60
const MONSTERS = ['zombie', 'zombie_villager', 'skeleton', 'creeper', 'spider', 'enderman', 'witch', 'drowned']
const ANIMALS = ['pig', 'cow', 'sheep', 'chicken']
// A /fill takes at most 32768 blocks: 181 x 181.
const LIT_RADIUS = 90

const alive = (bot, species) => species.flatMap((s) => bot.of(s)).filter((e) => !bot.dead(e))
const flatDistance = (e) => Math.hypot(e.x - 0.5, e.z - 0.5)

// Everything of `species` that appears within `ticks`, with its place of birth.
// `enough` ends the watch early once it holds for what was born.
async function births(bot, species, ticks, enough = () => false) {
  const known = new Set(species.flatMap((s) => bot.of(s)).map((e) => e.id))
  const born = new Map()
  const end = bot.now() + ticks
  while (bot.now() < end && !enough([...born.values()])) {
    for (const s of species) {
      for (const e of bot.of(s)) {
        if (!known.has(e.id) && !born.has(e.id)) born.set(e.id, { species: s, x: e.x, y: e.y, z: e.z, distance: flatDistance(e) })
      }
    }
    await bot.sleep(50)
  }
  return [...born.values()]
}

async function clear(bot) {
  await bot.cmd('gamerule doMobSpawning false')
  await bot.cmd('kill @e[type=!player]', 600)
}

async function measure(bot, ticks, enough) {
  await clear(bot)
  await bot.cmd('gamerule doMobSpawning true', 0)
  return births(bot, MONSTERS, ticks, enough)
}

async function lights(bot, block, filter) {
  const lo = `${-LIT_RADIUS} ${GROUND} ${-LIT_RADIUS}`
  const hi = `${LIT_RADIUS} ${GROUND} ${LIT_RADIUS}`
  await bot.cmd(`fill ${lo} ${hi} ${block} replace ${filter}`, 2500)
}

async function darkness(bot, facts) {
  await bot.cmd('time set noon')
  facts.noon = await measure(bot, 200)
  // Night falls with spawning already off, so that nothing is born before the measurement.
  await clear(bot)
  await bot.cmd('time set midnight')
  // A loaded server is slow to fill the night, so the watch lasts until the first zombies are there.
  facts.night = await measure(bot, 1200, (born) => born.length >= 8 && born.some((b) => b.species === 'zombie'))
  await clear(bot)
  await lights(bot, 'minecraft:light[level=15]', 'minecraft:air')
  await bot.cmd('gamerule doMobSpawning true', 0)
  facts.lit = (await births(bot, MONSTERS, 300)).map((b) => ({ ...b, inside: Math.max(Math.abs(b.x), Math.abs(b.z)) < LIT_RADIUS }))
  await clear(bot)
  await lights(bot, 'minecraft:air', 'minecraft:light')
}

async function rules(bot, facts) {
  await measure(bot, 150)
  const before = alive(bot, MONSTERS).length
  await bot.cmd('difficulty peaceful', 1000)
  facts.peaceful = { before, after: alive(bot, MONSTERS).length, born: (await births(bot, MONSTERS, 150)).length }
  await bot.cmd('difficulty easy')
  await clear(bot)
  facts.gameruleOff = (await births(bot, MONSTERS, 200)).length
}

// The flat world starts without animals, so every animal seen since the start was spawned by the server: whichever phase it
// appeared in, the cap holds them.
async function animals(bot, facts) {
  await bot.cmd('time set noon')
  await clear(bot)
  await bot.cmd('gamerule doMobSpawning true', 0)
  // Two rounds of the 400 tick animal cycle.
  await bot.ticks(900)
  facts.animals = ANIMALS.flatMap((s) => bot.of(s).map((e) => ({ species: s, distance: Math.hypot(e.bornX - 0.5, e.bornZ - 0.5) })))
}

async function walkAway(bot, facts) {
  await bot.cmd('time set midnight')
  await clear(bot)
  const far = await bot.summon('zombie', 0.5, GROUND, 6.5)
  const near = await bot.summon('zombie', 45.5, GROUND, 0.5)
  const cow = await bot.summon('cow', 0.5, GROUND, -6.5)
  await bot.goto(150.5, 0.5)
  await bot.ticks(100)
  await bot.goto(0.5, 0.5)
  await bot.ticks(60)
  facts.walkAway = { far: !bot.dead(far), near: !bot.dead(near), cow: !bot.dead(cow) }
}

run(async (bot, facts) => {
  bot.state.ground = GROUND
  await bot.cmd('gamerule doDaylightCycle false')
  await clear(bot)
  await bot.goto(0.5, 0.5)
  for (const part of [darkness, rules, animals, walkAway]) await part(bot, facts)
}, 8 * 60 * 1000)
