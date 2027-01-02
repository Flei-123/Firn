'use strict'
// A raid across a restart: `write` starts one and leaves during its first wave, `read` finds its raiders again and
// beats the wave. `node bot_mobraid_persist.cjs host port write|read` (through mob_persist_run.sh).
const { run } = require('./mob_kit.cjs')
const { RAIDERS, listen, living, raiders, village } = require('./raid_kit.cjs')

const phase = process.argv[4]
// High above the terrain, where the raiders cannot reach the villager.
const Y = 150
const KILL_ATTEMPTS = 3
// The pause between waves is 300 ticks.
const WAVE_LIMIT = 500

const barShown = async (bot, got) => !!(await bot.until(() => got.titles.some((t) => t.includes('event.minecraft.raid')), 300))
const arrived = async (bot, limit) => !!(await bot.until(() => living(bot, 'pillager').length >= 3, limit))

async function build(bot, got) {
  await bot.cmd('gamerule doMobSpawning false')
  await bot.cmd('gamerule doDaylightCycle false')
  await bot.cmd('gamerule doPatrolSpawning false')
  await bot.cmd(`fill -12 ${Y - 1} -6 6 ${Y - 1} 6 minecraft:stone`, 500)
  await bot.cmd(`tp MobBot 3.5 ${Y}.0 0.5`, 800)
  await bot.stand(3.5, Y, 0.5)
  await bot.cmd('kill @e[type=!player]', 800)
  await village(bot, Y)
  await bot.cmd('effect give MobBot minecraft:bad_omen 1000 0', 400)
  const facts = { barShown: await barShown(bot, got), firstWave: await arrived(bot, 900) }
  // The raiders march towards the village, into what stays loaded after the restart.
  await bot.ticks(200)
  return facts
}

// A kill only reaches what is loaded, so it is repeated until the next wave shows up.
async function killedUntilNextWave(bot) {
  for (let attempt = 0; attempt < KILL_ATTEMPTS; attempt++) {
    const before = new Set(raiders(bot).map((e) => e.id))
    for (const species of RAIDERS) await bot.cmd(`kill @e[type=minecraft:${species}]`, 300)
    if (await bot.until(() => living(bot, 'pillager').filter((e) => !before.has(e.id)).length >= 2, WAVE_LIMIT)) return true
  }
  return false
}

async function resume(bot) {
  await bot.cmd(`tp MobBot 3.5 ${Y}.0 0.5`, 800)
  await bot.stand(3.5, Y, 0.5)
  // The bar is not compared: the vanilla server sent this bot none after its restart.
  const facts = { raidersBack: await arrived(bot, 400) }
  // Nothing new may come while the saved wave lives.
  await bot.ticks(400)
  facts.noExtraWave = raiders(bot).length <= 12
  facts.nextWave = await killedUntilNextWave(bot)
  return facts
}

run(async (bot, facts) => {
  const got = listen(bot)
  facts.raid = await (phase === 'write' ? build : resume)(bot, got)
}, 600000)
