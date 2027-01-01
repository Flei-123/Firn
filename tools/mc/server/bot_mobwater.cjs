'use strict'
// Fish, pufferfish and squids: health, swimming, suffocating on land. `node bot_mobwater.cjs host port [scenario]`.
const { run } = require('./mob_kit.cjs')
const { reset, summonAt } = require('./mob_watch.cjs')

const SWIMMERS = ['cod', 'salmon', 'tropical_fish', 'pufferfish', 'squid', 'glow_squid']

async function pool(bot) {
  const g = bot.state.ground
  await bot.cmd(`fill 3 ${g} -5 11 ${g + 4} 5 minecraft:glass`, 400)
  await bot.cmd(`fill 4 ${g} -4 10 ${g + 4} 4 minecraft:water`, 600)
}

function swims(species) {
  return async (bot) => {
    await pool(bot)
    const e = await summonAt(bot, species, 8.5, 0.5)
    const start = { x: e.x, y: e.y, z: e.z }
    const moved = () => Math.hypot(e.x - start.x, e.y - start.y, e.z - start.z) > 1
    const got = { health: e.health, moves: !!(await bot.until(moved, 400)) }
    await bot.ticks(100)
    got.survivesInWater = !bot.dead(e)
    return got
  }
}

function suffocates(species) {
  return async (bot) => {
    const e = await summonAt(bot, species, 4.5, 0.5)
    return { survivesAtFirst: !(await bot.until(() => bot.dead(e), 100)), diesOnLand: !!(await bot.until(() => bot.dead(e), 700)) }
  }
}

// A trough of two blocks: the player stands in one, the fish cannot leave the other.
async function puffs(bot) {
  const g = bot.state.ground
  const seen = new Map()
  bot.client.on('entity_metadata', (d) => { for (const m of d.metadata) if (m.key === 17) seen.set(d.entityId, Math.max(m.value, seen.get(d.entityId) || 0)) })
  await bot.cmd(`fill 3 ${g} -1 6 ${g} 1 minecraft:glass`, 400)
  await bot.cmd(`fill 4 ${g} 0 5 ${g} 0 minecraft:water`, 400)
  const e = await summonAt(bot, 'pufferfish', 5.5, 0.5)
  await bot.cmd('gamemode survival MobBot', 200)
  const mark = bot.mark()
  await bot.cmd(`tp MobBot 4.5 ${g} 0.5`, 300)
  await bot.stand(4.5, g, 0.5)
  const got = { fullSize: !!(await bot.until(() => seen.get(e.id) === 2, 200)) }
  got.stings = !!(await bot.until(() => bot.since(mark, 'own_health').some((ev) => ev.value < 20), 100))
  return got
}

const SCENARIOS = { puffs }
for (const species of SWIMMERS) SCENARIOS[`${species}Swims`] = swims(species)
for (const species of ['cod', 'squid']) SCENARIOS[`${species}OnLand`] = suffocates(species)

run(async (bot, facts) => {
  const only = process.argv[4]
  await bot.cmd('difficulty hard')
  await bot.cmd('gamerule doMobSpawning false')
  await bot.cmd('gamerule doDaylightCycle false')
  await bot.cmd('gamerule doWeatherCycle false')
  for (const [name, scenario] of Object.entries(SCENARIOS)) {
    if (only && name !== only) continue
    await reset(bot)
    facts[name] = await scenario(bot)
  }
  await reset(bot)
}, 600000)
