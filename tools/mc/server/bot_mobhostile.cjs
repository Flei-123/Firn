'use strict'
// Drowned, zombie conversion and infection, zombie villager, enderman, witch. `node bot_mobhostile.cjs host port [scenario]`.
const { run } = require('./mob_kit.cjs')
const { watch, reset, hurtWithin, summonAt, holdPotion } = require('./mob_watch.cjs')

const EYE_ENDERMAN = 2.55
const EYE_PLAYER = 1.62
const STATUS_CURING = 16

async function drowned(bot) {
  const e = await summonAt(bot, 'drowned', 3.5, 0.5)
  const got = { health: e.health }
  await bot.cmd('gamemode survival MobBot', 200)
  got.attacksAtNight = await hurtWithin(bot, 200)
  await reset(bot)
  await bot.cmd('time set noon')
  await summonAt(bot, 'drowned', 6.5, 0.5)
  await bot.cmd('gamemode survival MobBot', 200)
  got.attacksByDayOnLand = await hurtWithin(bot, 60)
  return got
}

async function soaked(bot) {
  const g = bot.state.ground
  await bot.cmd(`fill 4 ${g} -2 8 ${g + 3} 2 minecraft:glass`, 400)
  await bot.cmd(`fill 5 ${g} -1 7 ${g + 3} 1 minecraft:water`, 400)
  const zombies = bot.of('drowned').length
  await summonAt(bot, 'zombie', 6.5, 0.5)
  const became = !!(await bot.until(() => bot.of('drowned').length > zombies, 1400))
  return { becomesDrowned: became }
}

async function infection(bot) {
  const g = bot.state.ground
  // A cell two blocks long, so the villager cannot run.
  await bot.cmd(`fill 4 ${g} -1 7 ${g + 2} 1 minecraft:glass`, 400)
  await bot.cmd(`fill 5 ${g} 0 6 ${g + 2} 0 minecraft:air`, 400)
  await summonAt(bot, 'villager', 5.5, 0.5)
  await summonAt(bot, 'zombie', 6.5, 0.5)
  return { villagerRises: !!(await bot.until(() => bot.of('zombie_villager').find((z) => !z.gone), 1200)) }
}

async function cure(bot, seen) {
  const e = await summonAt(bot, 'zombie_villager', 2.0, 0.5)
  const got = { health: e.health }
  const curing = () => (seen.status.get(e.id) || new Set()).has(STATUS_CURING)
  const apple = async () => {
    await bot.hold('golden_apple')
    await bot.stand(e.x - 1.5, bot.state.ground, e.z, -90)
    bot.interact(e)
    await bot.ticks(15)
  }
  await apple()
  got.curedWithoutWeakness = curing()
  await holdPotion(bot, 'splash_potion', 'weakness')
  bot.client.write('position_look', { ...bot.state.pos, x: e.x, z: e.z, yaw: 0, pitch: 90, onGround: true })
  await bot.ticks(2)
  bot.client.write('use_item', { hand: 0, sequence: 1 })
  await bot.ticks(30)
  await apple()
  got.curedWhenWeak = curing()
  return got
}

function lookAt(bot, e) {
  const p = bot.state.pos
  const dx = e.x - p.x, dz = e.z - p.z, dy = e.y + EYE_ENDERMAN - (p.y + EYE_PLAYER)
  const yaw = -Math.atan2(dx, dz) * 180 / Math.PI
  const pitch = -Math.atan2(dy, Math.hypot(dx, dz)) * 180 / Math.PI
  bot.client.write('position_look', { ...p, yaw, pitch, onGround: true })
}

async function enderman(bot, seen) {
  const e = await summonAt(bot, 'enderman', 8.5, 0.5)
  const got = { health: e.health }
  bot.client.write('position_look', { ...bot.state.pos, yaw: 90, pitch: 0, onGround: true })
  await bot.cmd('gamemode survival MobBot', 200)
  got.attacksUnprovoked = await hurtWithin(bot, 80)
  // A stared-at enderman stands still, so the bot looks long enough to anger it and then away.
  let beats = 0
  got.attacksWhenStared = await hurtWithin(bot, 600, async () => {
    if (beats++ % 12 < 4) lookAt(bot, e)
    else bot.client.write('position_look', { ...bot.state.pos, yaw: 90, pitch: 0, onGround: true })
  })
  got.creepy = (seen.flags.get(e.id) || new Set()).size > 0
  return got
}

async function endermanBlocks(bot, seen) {
  const g = bot.state.ground
  await bot.goto(-6, -6)
  // A flowered pen, so the enderman cannot wander away from what it may take.
  await bot.cmd(`fill 2 ${g} -2 6 ${g + 2} 2 minecraft:glass`, 400)
  await bot.cmd(`fill 3 ${g} -1 5 ${g + 2} 1 minecraft:air`, 400)
  await bot.cmd(`fill 3 ${g} -1 5 ${g} 1 minecraft:dandelion`, 400)
  const e = await summonAt(bot, 'enderman', 4.5, 0.5)
  return { carries: !!(await bot.until(() => seen.blocks.get(e.id), 2400)) }
}

async function endermanWater(bot) {
  const g = bot.state.ground
  await bot.cmd(`fill 2 ${g} -2 6 ${g} 2 minecraft:glass`, 400)
  await bot.cmd(`fill 3 ${g} -1 5 ${g} 1 minecraft:water`, 400)
  const e = await summonAt(bot, 'enderman', 4.5, 0.5)
  return { leavesWater: !!(await bot.until(() => Math.abs(e.x - 4.5) > 2 || Math.abs(e.z - 0.5) > 2, 600)) }
}

async function witch(bot) {
  const e = await summonAt(bot, 'witch', 6.5, 0.5)
  const got = { health: e.health }
  const thrown = () => bot.of('potion').length
  const before = thrown()
  await bot.cmd('gamemode survival MobBot', 200)
  got.hurts = await hurtWithin(bot, 400)
  got.throwsPotion = thrown() > before
  return got
}

const SCENARIOS = { drowned, soaked, infection, cure, enderman, endermanBlocks, endermanWater, witch }

run(async (bot, facts) => {
  const only = process.argv[4]
  const seen = watch(bot)
  // mob_pair.sh sets the difficulty on vanilla only.
  await bot.cmd('difficulty hard')
  await bot.cmd('gamerule doMobSpawning false')
  await bot.cmd('gamerule doDaylightCycle false')
  await bot.cmd('gamerule doWeatherCycle false')
  for (const [name, scenario] of Object.entries(SCENARIOS)) {
    if (only && name !== only) continue
    await reset(bot)
    facts[name] = await scenario(bot, seen)
  }
  await reset(bot)
}, 600000)
