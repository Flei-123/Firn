'use strict'
// How a shulker clings to blocks. `node bot_mobshulker.cjs host port [scenario,...]`.
const { run } = require('./mob_kit.cjs')
const { reset, summonAt } = require('./mob_watch.cjs')

const ATTACH_FACE_KEY = 16

function faces(bot) {
  const seen = new Map()
  bot.client.on('entity_metadata', (d) => {
    for (const m of d.metadata) if (m.key === ATTACH_FACE_KEY) seen.set(d.entityId, m.value)
  })
  // Down is the default and is never sent.
  return (e) => seen.get(e.id) ?? 0
}

const cell = (e) => [e.x, e.y, e.z].map(Math.floor)

// Summons in the middle of the cell `dy` above the ground, after `blocks` were placed.
function clings(blocks, dy) {
  return async (bot) => {
    const face = faces(bot)
    const g = bot.state.ground
    for (const [x, y, z] of blocks) await bot.cmd(`setblock ${x} ${g + y} ${z} minecraft:stone`, 300)
    const e = await bot.summon('shulker', 5.5, g + dy, 0.5)
    await bot.ticks(20)
    const [x, y, z] = cell(e)
    return { face: face(e), stayed: x === 5 && y === g + dy && z === 0 }
  }
}

// The block it hangs on is taken away: it must find another hold somewhere.
async function losesHold(bot) {
  const face = faces(bot)
  const g = bot.state.ground
  await bot.cmd(`setblock 6 ${g + 3} 0 minecraft:stone`, 300)
  const e = await bot.summon('shulker', 5.5, g + 3, 0.5)
  await bot.ticks(20)
  const before = face(e)
  await bot.cmd(`setblock 6 ${g + 3} 0 minecraft:air`, 300)
  const moved = !!(await bot.until(() => cell(e).join() !== `5,${g + 3},0`, 100))
  return { before, moved }
}

const SCENARIOS = {
  floor: clings([], 0),
  eastWall: clings([[6, 3, 0]], 3),
  westWall: clings([[4, 3, 0]], 3),
  southWall: clings([[5, 3, 1]], 3),
  northWall: clings([[5, 3, -1]], 3),
  ceiling: clings([[5, 4, 0]], 3),
  losesHold,
}

run(async (bot, facts) => {
  const only = process.argv[4]
  await bot.cmd('difficulty hard')
  await bot.cmd('gamerule doMobSpawning false')
  for (const [name, scenario] of Object.entries(SCENARIOS)) {
    if (only && !only.split(',').includes(name)) continue
    await reset(bot)
    facts[name] = await scenario(bot)
  }
  await reset(bot)
}, 600000)
