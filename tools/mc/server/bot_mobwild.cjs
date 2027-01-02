'use strict'
// Natural spawning where the flat world allows it: bats in a dark hall, glow squids in dark water. `node bot_mobwild.cjs host port`.
const { run } = require('./mob_kit.cjs')
const { reset } = require('./mob_watch.cjs')

// A closed stone box from (x0, g, -10) to (x1, g + 5, 10) with `inside` in it; no light gets in.
async function hall(bot, x0, x1, inside) {
  const g = bot.state.ground
  await bot.cmd(`fill ${x0} ${g} -10 ${x1} ${g + 5} 10 minecraft:stone`, 600)
  await bot.cmd(`fill ${x0 + 1} ${g + 1} -9 ${x1 - 1} ${g + 4} 9 minecraft:${inside}`, 600)
}

async function wildlife(bot) {
  await hall(bot, 32, 52, 'water')
  await hall(bot, -52, -32, 'air')
  await bot.cmd('gamerule doMobSpawning true')
  const got = { glowSquids: false, bats: false }
  await bot.until(() => {
    got.glowSquids = got.glowSquids || bot.of('glow_squid').length > 0
    got.bats = got.bats || bot.of('bat').length > 0
    return got.glowSquids && got.bats
  }, 6000)
  await bot.cmd('gamerule doMobSpawning false')
  return got
}

run(async (bot, facts) => {
  await bot.cmd('difficulty hard')
  await bot.cmd('gamerule doMobSpawning false')
  await bot.cmd('gamerule doDaylightCycle false')
  await bot.cmd('gamerule doWeatherCycle false')
  await reset(bot)
  facts.wildlife = await wildlife(bot)
}, 600000)
