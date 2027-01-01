'use strict'
// Blaze and ghast: attacks, fireballs, synced flags, flight, water. `node bot_mobnether.cjs host port [scenario]`.
const { run } = require('./mob_kit.cjs')
const { reset, hurtWithin, summonAt } = require('./mob_watch.cjs')

// Every metadata value seen per entity and index, as "id:key=value".
function metaLog(bot) {
  const seen = new Set()
  bot.client.on('entity_metadata', (d) => { for (const m of d.metadata) seen.add(`${d.entityId}:${m.key}=${m.value}`) })
  return (e, value) => [...seen].some((s) => s.startsWith(`${e.id}:`) && s.endsWith(`=${value}`) && !s.startsWith(`${e.id}:0=`))
}

async function blaze(bot, saw) {
  const e = await summonAt(bot, 'blaze', 8.5, 0.5)
  const balls = bot.of('small_fireball').length
  await bot.cmd('gamemode survival MobBot', 200)
  const got = { hurts: await hurtWithin(bot, 400) }
  got.shootsSmallFireballs = bot.of('small_fireball').length > balls
  got.glows = saw(e, 1)
  return got
}

async function blazeInWater(bot) {
  const g = bot.state.ground
  await bot.cmd(`fill 4 ${g} -2 8 ${g + 3} 2 minecraft:glass`, 400)
  await bot.cmd(`fill 5 ${g} -1 7 ${g + 3} 1 minecraft:water`, 400)
  const e = await summonAt(bot, 'blaze', 6.5, 0.5)
  return { waterKills: !!(await bot.until(() => bot.dead(e), 600)) }
}

async function ghast(bot, saw) {
  const g = bot.state.ground
  await bot.cmd('gamerule mobGriefing false')
  const e = await bot.summon('ghast', 20.5, g, 0.5)
  await bot.ticks(10)
  const balls = bot.of('fireball').length
  await bot.cmd('gamemode survival MobBot', 200)
  const got = { hurts: await hurtWithin(bot, 600) }
  got.shootsFireballs = bot.of('fireball').length > balls
  got.opensMouth = saw(e, true)
  await bot.cmd('gamerule mobGriefing true')
  return got
}

async function ghastDrifts(bot) {
  const e = await bot.summon('ghast', 0.5, bot.state.ground + 20, 20.5)
  const start = { y: e.y }
  await bot.ticks(200)
  return { staysAloft: e.y > bot.state.ground + 2, fell: start.y - e.y > 16 }
}

const SCENARIOS = { blaze, blazeInWater, ghast, ghastDrifts }

run(async (bot, facts) => {
  const only = process.argv[4]
  const saw = metaLog(bot)
  await bot.cmd('difficulty hard')
  await bot.cmd('gamerule doMobSpawning false')
  await bot.cmd('gamerule doDaylightCycle false')
  await bot.cmd('gamerule doWeatherCycle false')
  for (const [name, scenario] of Object.entries(SCENARIOS)) {
    if (only && name !== only) continue
    await reset(bot)
    facts[name] = await scenario(bot, saw)
  }
  await reset(bot)
}, 600000)
