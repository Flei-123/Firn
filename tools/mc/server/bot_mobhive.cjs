'use strict'
// A bee's day: nectar from a flower, into the hive, out again with honey; home at night; out when the hive is broken.
// `node bot_mobhive.cjs host port`.
const { run } = require('./mob_kit.cjs')
const { reset } = require('./mob_watch.cjs')

const FLAGS_KEY = 17
const NECTAR_FLAG = 8
const LEVELS = 6

// A glass room, so the bee cannot wander off, with a hive facing south inside.
async function room(bot) {
  const g = bot.state.ground
  await bot.cmd('kill @e[type=!player]', 800)
  await bot.cmd(`fill 3 ${g} 3 11 ${g + 5} 11 minecraft:glass`, 500)
  await bot.cmd(`fill 4 ${g} 4 10 ${g + 4} 10 minecraft:air`, 500)
  await bot.cmd(`setblock 7 ${g + 1} 5 minecraft:beehive[facing=south]`, 500)
}

function watchRoom(bot) {
  const got = { nectar: new Set(), honey: 0 }
  const hive = bot.data.blocksByName.beehive
  const level = (state) => {
    if (state >= hive.minStateId && state <= hive.maxStateId) got.honey = Math.max(got.honey, (state - hive.minStateId) % LEVELS)
  }
  bot.client.on('entity_metadata', (d) => {
    for (const m of d.metadata) if (m.key === FLAGS_KEY && typeof m.value === 'number' && m.value & NECTAR_FLAG) got.nectar.add(d.entityId)
  })
  bot.client.on('block_change', (d) => level(d.type))
  bot.client.on('multi_block_change', (d) => { for (const r of d.records) level(r >> 12) })
  return got
}

const alive = (bot) => bot.of('bee').filter((e) => !e.gone)

async function honeyRun(bot, got) {
  const g = bot.state.ground
  await room(bot)
  await bot.cmd(`setblock 7 ${g} 8 minecraft:poppy`, 500)
  const bee = await bot.summon('bee', 6.5, g + 1, 8.5)
  const nectar = !!(await bot.until(() => got.nectar.has(bee.id), 3000))
  const entered = !!(await bot.until(() => bee.gone, 1200))
  const left = bot.now()
  const back = !!(await bot.until(() => alive(bot).length > 0, 3200))
  const inside = bot.now() - left
  process.stderr.write(`inside for ${inside} ticks\n`)
  await bot.ticks(20)
  return { nectar, entered, cameOut: back, stayedLong: inside > 2300, honey: got.honey }
}

async function nightAndBreak(bot) {
  const g = bot.state.ground
  await room(bot)
  await bot.cmd('time set midnight', 500)
  const bee = await bot.summon('bee', 6.5, g + 1, 8.5)
  const sheltered = !!(await bot.until(() => bee.gone, 2400))
  await bot.ticks(700)
  const stayed = alive(bot).length === 0
  // Mined by hand in survival; vanilla frees nobody when a command removes the hive.
  await bot.cmd(`tp MobBot 7.5 ${g} 7.5`, 500)
  await bot.cmd('gamemode survival MobBot', 300)
  const location = { x: 7, y: g + 1, z: 5 }
  bot.client.write('block_dig', { status: 0, location, face: 3, sequence: 2 })
  // By hand a wooden hive takes 18 ticks.
  await bot.ticks(40)
  bot.client.write('block_dig', { status: 2, location, face: 3, sequence: 3 })
  const freed = !!(await bot.until(() => alive(bot).length > 0, 100))
  await bot.cmd('gamemode creative MobBot', 300)
  await bot.cmd('time set noon')
  return { sheltered, stayed, freed }
}

run(async (bot, facts) => {
  await bot.cmd('difficulty easy')
  await bot.cmd('gamerule doMobSpawning false')
  await bot.cmd('gamerule doDaylightCycle false')
  await bot.cmd('gamerule doWeatherCycle false')
  await reset(bot)
  await bot.cmd('time set noon')
  await bot.cmd('gamemode creative MobBot', 300)
  await bot.stand(0.5, bot.state.ground, 0.5)
  facts.honey = await honeyRun(bot, watchRoom(bot))
  facts.night = await nightAndBreak(bot)
}, 1500000)
