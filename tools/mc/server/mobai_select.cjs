'use strict'
// Selector and chunk scenarios: /kill, /tp and /damage aimed at mobs, and mobs and arrows that stay through being unloaded.

const FAR = 600
const AT = [[3, 3], [6, 3], [9, 3]]
const EAST = -90

const alive = (bot, species) => bot.of(species).filter((e) => !bot.dead(e))
const counts = (bot) => [alive(bot, 'cow').length, alive(bot, 'pig').length]
const spot = (e) => [Math.round(e.x), Math.round(e.z)]

async function select(bot, facts) {
  const y = bot.state.ground
  await bot.goto(0, 0)
  await bot.cmd('kill @e[type=!player]', 1000)
  const cows = []
  for (const [x, z] of AT) cows.push(await bot.summon('cow', x + 0.5, y, z + 0.5))
  for (const [x, z] of AT) await bot.summon('pig', -x - 0.5, y, z + 0.5)
  const got = { start: counts(bot) }
  await bot.cmd('kill @e[type=pig]', 1500)
  got.pigsKilled = counts(bot)
  await bot.cmd('kill @e[type=cow,distance=..2]', 1500)
  got.noneInReach = counts(bot)
  await bot.cmd('kill @e[type=cow,limit=1,sort=nearest]', 1500)
  got.nearest = counts(bot)
  const mark = bot.mark()
  await bot.cmd('damage @e[type=cow,limit=1,sort=nearest] 4', 800)
  got.hurt = bot.since(mark, 'health').map((e) => e.value).filter((v) => v > 0)
  await bot.cmd(`tp @e[type=cow,limit=1,sort=furthest] 20.5 ${y} 20.5`, 800)
  got.moved = alive(bot, 'cow').some((e) => Math.hypot(e.x - 20.5, e.z - 20.5) < 3)
  await bot.cmd('kill @e[type=!player]', 1500)
  got.cleared = counts(bot)
  facts.select = got
}

async function shootGround(bot, y) {
  await bot.hold('bow')
  await bot.cmd(`tp MobBot 0.5 ${y} -10.5`, 500)
  bot.client.write('position_look', { x: 0.5, y, z: -10.5, yaw: EAST, pitch: 30, onGround: true })
  await bot.sleep(200)
  bot.client.write('use_item', { hand: 0, sequence: 0 })
  await bot.ticks(8)
  bot.client.write('block_dig', { status: 5, location: { x: 0, y: 0, z: 0 }, face: 0, sequence: 0 })
  await bot.ticks(40)
}

async function unload(bot, facts) {
  const y = bot.state.ground
  await bot.goto(0, 0)
  await bot.cmd('kill @e[type=!player]', 1000)
  const cow = await bot.summon('cow', 4.5, y, 4.5)
  await bot.cmd('damage @e[type=cow,limit=1,sort=nearest] 3', 500)
  await shootGround(bot, y)
  const before = { cows: alive(bot, 'cow').length, arrows: alive(bot, 'arrow').length, health: cow.health }
  await bot.goto(FAR, 0.5)
  await bot.ticks(120)
  const away = { cows: alive(bot, 'cow').length, arrows: alive(bot, 'arrow').length }
  await bot.goto(0.5, 0.5)
  await bot.ticks(100)
  const back = alive(bot, 'cow')
  facts.unload = { before, away, after: { cows: back.length, arrows: alive(bot, 'arrow').length, health: back[0] && back[0].health, near: back[0] ? spot(back[0]) : null } }
  await bot.cmd('kill @e[type=!player]', 1000)
}

module.exports = { select, unload }
