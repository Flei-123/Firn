'use strict'
// Pillager, vindicator, evoker, vex and ravager: gear, attacks, spells, synced flags. `node bot_mobillager.cjs host port [scenario]`.
const { run } = require('./mob_kit.cjs')
const { watch, reset, hurtWithin, summonAt } = require('./mob_watch.cjs')

const FULL_HEALTH = 20

// Every metadata value seen per entity and index.
function metaLog(bot) {
  const seen = new Set()
  bot.client.on('entity_metadata', (d) => { for (const m of d.metadata) seen.add(`${d.entityId}:${m.key}=${m.value}`) })
  return (e, key, value) => seen.has(`${e.id}:${key}=${value}`)
}

// Health left after the first hit of a survival bot, -1 when none came.
async function firstHit(bot, limit) {
  await survive(bot)
  const mark = bot.mark()
  const hit = await bot.until(() => bot.since(mark, 'own_health').find((ev) => ev.value < FULL_HEALTH), limit)
  return hit ? hit.value : -1
}

// A scenario before may have left the bot nearly dead.
async function survive(bot, resistance) {
  await bot.cmd('gamemode survival MobBot', 200)
  await bot.cmd('effect give MobBot minecraft:instant_health 1 5', 100)
  if (resistance !== undefined) await bot.cmd(`effect give MobBot minecraft:resistance 120 ${resistance}`)
}

const apart = (a, b) => Math.hypot(a.x - b.x, a.z - b.z)

async function pillager(bot, { saw, got }) {
  const e = await summonAt(bot, 'pillager', 6.5, 0.5)
  const arrows = bot.of('arrow').length
  const left = await firstHit(bot, 400)
  return {
    health: e.health, holds: got.gear.get(e.id), charges: saw(e, 17, true), shoots: bot.of('arrow').length > arrows,
    arrowHurts: left >= 13 && left <= 15,
  }
}

async function vindicator(bot, { got }) {
  const e = await summonAt(bot, 'vindicator', 6.5, 0.5)
  const left = await firstHit(bot, 300)
  return { health: e.health, holds: got.gear.get(e.id), axeHurtsHard: left >= 0 && left <= 1, comesClose: apart(e, { x: 0, z: 0 }) < 3 }
}

async function fangs(bot, { saw }) {
  const e = await summonAt(bot, 'evoker', 10.5, 0.5)
  const before = bot.of('evoker_fangs').length
  await survive(bot, 3)
  const came = await bot.until(() => bot.of('evoker_fangs').length > before, 400)
  const vex = await bot.until(() => bot.of('vex').find((v) => !v.gone), 600)
  return { health: e.health, castsFangs: saw(e, 17, 2), fangsAppear: !!came, castsVex: saw(e, 17, 1), vexAppears: !!vex }
}

// Vexes are removed as they come, so that every hit is a fang: six points of magic, half as much again on hard.
async function fangsBite(bot) {
  await summonAt(bot, 'evoker', 10.5, 0.5)
  await survive(bot)
  const mark = bot.mark()
  let bitten = false
  for (let waited = 0; waited < 600 && !bitten; waited += 5) {
    await bot.cmd('kill @e[type=minecraft:vex]', 0)
    await bot.ticks(5)
    for (const ev of bot.since(mark, 'own_health')) bitten = bitten || ev.value === FULL_HEALTH - 9
  }
  return { bitesForNine: bitten, jawsSnap: bot.since(mark, 'status').some((ev) => ev.value === 4) }
}

async function evokerRuns(bot) {
  const e = await summonAt(bot, 'evoker', 3.5, 0.5)
  await survive(bot, 4)
  return { keepsAway: !!(await bot.until(() => apart(e, { x: 0, z: 0 }) > 5, 400)) }
}

async function wololo(bot) {
  const g = bot.state.ground
  const sheep = await summonAt(bot, 'sheep', 1.5, 0.5)
  await bot.hold('blue_dye')
  await bot.stand(sheep.x - 1.5, g, sheep.z, -90)
  bot.interact(sheep)
  const blue = await bot.until(() => sheep.wool === 11, 40)
  const e = await summonAt(bot, 'evoker', 4.5, 2.5)
  const red = await bot.until(() => sheep.wool === 14, 500)
  return { dyedBlue: !!blue, evoker: !!e, turnsRed: !!red }
}

// Boxed in stone, only a creature that ignores blocks gets out.
async function vexEscapes(bot, { got }) {
  const g = bot.state.ground
  await bot.cmd(`fill 6 ${g} -1 8 ${g + 3} 1 minecraft:stone hollow`, 400)
  const e = await summonAt(bot, 'vex', 7.5, 0.5)
  const out = await bot.until(() => Math.abs(e.x - 7.5) > 1.6 || Math.abs(e.z - 0.5) > 1.6 || e.y > g + 4, 600)
  return { health: e.health, holds: got.gear.get(e.id), leavesTheBox: !!out }
}

async function vexCharges(bot, { saw }) {
  await survive(bot, 2)
  const e = await summonAt(bot, 'vex', 6.5, 0.5)
  const mark = bot.mark()
  const hurt = await bot.until(() => bot.since(mark, 'own_health').some((ev) => ev.value < FULL_HEALTH), 1800)
  return { charges: saw(e, 16, 1), hurts: !!hurt }
}

async function ravager(bot) {
  const e = await summonAt(bot, 'ravager', 7.5, 0.5)
  const mark = bot.mark()
  const left = await firstHit(bot, 300)
  return { health: e.health, ramsHard: left >= 1 && left <= 3, showsAttack: bot.since(mark, 'status', e.id).some((ev) => ev.value === 4) }
}

async function ravagerTramples(bot) {
  const g = bot.state.ground
  // A canopy at head height: the ravager sees the bot below it but cannot pass.
  await bot.cmd(`fill 4 ${g + 2} -12 4 ${g + 2} 12 minecraft:oak_leaves[persistent=true]`, 400)
  await survive(bot, 4)
  const e = await summonAt(bot, 'ravager', 8.5, 0.5)
  return { getsThrough: !!(await bot.until(() => e.x < 3, 600)) }
}

const SCENARIOS = { pillager, vindicator, fangs, fangsBite, evokerRuns, wololo, vexEscapes, vexCharges, ravager, ravagerTramples }

run(async (bot, facts) => {
  const only = process.argv[4]
  const tools = { saw: metaLog(bot), got: watch(bot) }
  await bot.cmd('difficulty hard')
  await bot.cmd('gamerule doMobSpawning false')
  await bot.cmd('gamerule doDaylightCycle false')
  await bot.cmd('gamerule doWeatherCycle false')
  for (const [name, scenario] of Object.entries(SCENARIOS)) {
    if (only && name !== only) continue
    await reset(bot)
    facts[name] = await scenario(bot, tools)
  }
  await reset(bot)
}, 900000)
