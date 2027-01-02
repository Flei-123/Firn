'use strict'
// The warden's senses and life cycle. `node bot_mobwarden.cjs host port [scenario,...]`.
const { run } = require('./mob_kit.cjs')
const { reset, summonAt } = require('./mob_watch.cjs')

const STATUS_TENDRILS = 61
const POSE_KEY = 6
const POSE = { roaring: 11, emerging: 13, digging: 14 }
const SNEAK_ON = 0
const SNEAK_OFF = 1
const WALK_STEP = 0.25

function poses(bot) {
  const seen = new Map()
  bot.client.on('entity_metadata', (d) => {
    for (const m of d.metadata) {
      if (m.key !== POSE_KEY) continue
      if (!seen.has(d.entityId)) seen.set(d.entityId, new Set())
      seen.get(d.entityId).add(m.value)
    }
  })
  return (id, pose) => !!seen.get(id)?.has(pose)
}

const tendrils = (bot, mark, e) => bot.since(mark, 'status', e.id).some((ev) => ev.value === STATUS_TENDRILS)

// Walks along z between two spots, one quarter block per tick, as a real client does.
async function pace(bot, x, laps) {
  const g = bot.state.ground
  for (let lap = 0; lap < laps; lap++) {
    for (let i = 0; i <= 12; i++) {
      await bot.stand(x, g, lap % 2 ? 3.5 - i * WALK_STEP : 0.5 + i * WALK_STEP)
      await bot.ticks(1)
    }
  }
}

async function wardenAndWalker(bot, gamemode) {
  const e = await summonAt(bot, 'warden', 10.5, 0.5)
  await bot.goto(0.5, 0.5)
  if (gamemode !== 'creative') await bot.cmd(`gamemode ${gamemode} MobBot`, 300)
  return e
}

const sneak = (bot, on) => bot.client.write('entity_action', { entityId: bot.state.me, actionId: on ? SNEAK_ON : SNEAK_OFF, jumpBoost: 0 })

async function feelsSteps(bot) {
  const e = await wardenAndWalker(bot, 'survival')
  const mark = bot.mark()
  await pace(bot, 0.5, 2)
  return { tendrils: !!(await bot.until(() => tendrils(bot, mark, e), 60)) }
}

async function deafToSneaking(bot) {
  const e = await summonAt(bot, 'warden', 10.5, 0.5)
  await bot.goto(0.5, 0.5)
  sneak(bot, true)
  await bot.cmd('gamemode survival MobBot', 300)
  const mark = bot.mark()
  await pace(bot, 0.5, 4)
  await bot.ticks(20)
  sneak(bot, false)
  return { tendrils: tendrils(bot, mark, e) }
}

async function deafToCreative(bot) {
  const e = await wardenAndWalker(bot, 'creative')
  const mark = bot.mark()
  await pace(bot, 0.5, 4)
  await bot.ticks(20)
  return { tendrils: tendrils(bot, mark, e) }
}

// Steps keep coming until it roars, then it comes for the walker.
async function roarsAtNoise(bot) {
  const posed = poses(bot)
  await bot.cmd('effect give MobBot minecraft:resistance 600 4', 150)
  const e = await wardenAndWalker(bot, 'survival')
  for (let i = 0; i < 30 && !posed(e.id, POSE.roaring); i++) await pace(bot, 0.5, 1)
  const roared = posed(e.id, POSE.roaring)
  const arrived = !!(await bot.until(() => Math.hypot(e.x - 0.5, e.z - 0.5) < 4, 400))
  return { roared, arrived }
}

// Left alone for a minute it digs itself away.
async function digsAway(bot) {
  const posed = poses(bot)
  const e = await summonAt(bot, 'warden', 6.5, 0.5)
  await bot.until(() => e.gone, 1500)
  return { digPose: posed(e.id, POSE.digging), gone: e.gone }
}

// Steps off and on the shrieker until it has warned `times` times.
async function shriek(bot, times, stopWhen) {
  const g = bot.state.ground
  for (let i = 0; i < times && !stopWhen(); i++) {
    await bot.stand(2.5, g, 0.5)
    await bot.ticks(5)
    await bot.stand(0.5, g + 0.5, 0.5)
    await bot.ticks(230)
  }
}

function emerge(canSummon, warnings) {
  return async (bot) => {
    const posed = poses(bot)
    const g = bot.state.ground
    await bot.cmd('effect give MobBot minecraft:resistance 600 4', 150)
    await bot.cmd(`setblock 0 ${g} 0 minecraft:sculk_shrieker[can_summon=${canSummon}]`, 400)
    await bot.cmd('gamemode survival MobBot', 300)
    // Only wardens this shrieker brings, not the tail of an earlier case.
    const known = new Set(bot.of('warden').map((w) => w.id))
    const wardens = () => bot.of('warden').filter((w) => !w.gone && !known.has(w.id))
    await shriek(bot, warnings, () => wardens().length > 0)
    const e = await bot.until(() => wardens()[0], 100)
    if (!e) return { warden: false }
    const emerging = !!(await bot.until(() => posed(e.id, POSE.emerging), 40))
    // Creative, or vanilla kicks the bot for standing on nothing.
    await bot.cmd('gamemode creative MobBot', 100)
    await bot.ticks(160)
    return { warden: true, emerging }
  }
}

const SCENARIOS = {
  feelsSteps, deafToSneaking, deafToCreative, roarsAtNoise, digsAway,
  emerges: emerge(true, 5), artificialShrieker: emerge(false, 5),
}

run(async (bot, facts) => {
  const only = process.argv[4]
  await bot.cmd('difficulty hard')
  await bot.cmd('gamerule doMobSpawning false')
  await bot.cmd('gamerule doDaylightCycle false')
  await bot.cmd('gamerule doWeatherCycle false')
  for (const [name, scenario] of Object.entries(SCENARIOS)) {
    if (only && !only.split(',').includes(name)) continue
    await reset(bot)
    facts[name] = await scenario(bot)
  }
  await reset(bot)
}, 900000)
