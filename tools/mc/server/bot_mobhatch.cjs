'use strict'
// Mobs in buckets, frog spawn, tadpoles and turtle eggs. `node bot_mobhatch.cjs host port [buckets,eggs,frogs,spawn]`.
const { run } = require('./mob_kit.cjs')
const { reset } = require('./mob_watch.cjs')

const BUCKETABLE = ['cod', 'salmon', 'tropical_fish', 'pufferfish', 'axolotl', 'tadpole']
const HELD = 36
const FEEDS = 60
const HATCH_LIMIT = 13000

// The item the server last put into the held slot.
function hand(bot) {
  const held = { name: null }
  const name = (item) => (item && item.present ? bot.data.items[item.itemId].name : 'empty')
  bot.client.on('set_slot', (d) => { if (d.windowId === 0 && d.slot === HELD) held.name = name(d.item) })
  bot.client.on('window_items', (d) => { if (d.windowId === 0) held.name = name(d.items[HELD]) })
  return held
}

function blocks(bot) {
  const seen = new Map()
  const key = (x, y, z) => `${x} ${y} ${z}`
  bot.client.on('block_change', (d) => seen.set(key(d.location.x, d.location.y, d.location.z), d.type))
  bot.client.on('multi_block_change', (d) => {
    const c = d.chunkCoordinates
    for (const r of d.records) seen.set(key(c.x * 16 + ((r >> 8) & 15), c.y * 16 + (r & 15), c.z * 16 + ((r >> 4) & 15)), r >> 12)
  })
  return seen
}

const isBlock = (bot, name, state) => {
  const b = bot.data.blocksByName[name]
  return state >= b.minStateId && state <= b.maxStateId
}

async function bucket(bot, held, species) {
  const g = bot.state.ground
  await bot.cmd('kill @e[type=!player]', 800)
  await bot.cmd(`fill 2 ${g - 1} -1 4 ${g - 1} 1 minecraft:water`, 300)
  await bot.cmd('gamemode creative MobBot', 300)
  await bot.stand(1.5, g, 0.5, -90)
  const mob = await bot.summon(species, 3.5, g - 0.5, 0.5)
  await bot.hold('water_bucket')
  await bot.cmd('gamemode survival MobBot', 300)
  held.name = null
  bot.interact(mob)
  const caught = !!(await bot.until(() => mob.gone && held.name === `${species}_bucket`, 60))
  // Poured onto solid ground away from the pool.
  await bot.cmd(`fill 2 ${g - 1} -1 4 ${g - 1} 1 minecraft:stone`, 300)
  await bot.cmd(`tp MobBot 1.5 ${g} 0.5`, 500)
  // The kit answers the teleport with a level look, so the downward look comes after it.
  bot.client.write('look', { yaw: -90, pitch: 47, onGround: true })
  await bot.ticks(5)
  const before = new Set(bot.of(species).map((e) => e.id))
  bot.client.write('use_item', { hand: 0, sequence: 1 })
  const poured = !!(await bot.until(() => bot.of(species).some((e) => !before.has(e.id)) && held.name === 'bucket', 60))
  await bot.cmd(`fill 1 ${g} -3 5 ${g + 1} 3 minecraft:air`, 500)
  process.stderr.write(`${species} held ${held.name}\n`)
  return { caught, poured }
}

async function turtleEggs(bot, seen) {
  const g = bot.state.ground
  await bot.cmd('kill @e[type=!player]', 800)
  await bot.cmd(`fill 6 ${g - 1} 6 6 ${g - 1} 6 minecraft:sand`)
  await bot.cmd(`fill 9 ${g - 1} 6 9 ${g - 1} 6 minecraft:stone`)
  await bot.cmd(`setblock 6 ${g} 6 minecraft:turtle_egg[eggs=3]`)
  await bot.cmd(`setblock 9 ${g} 6 minecraft:turtle_egg[eggs=3]`, 500)
  seen.clear()
  await bot.cmd('time set 21500')
  await bot.cmd('gamerule randomTickSpeed 1000')
  await bot.until(() => bot.of('turtle').filter((e) => !e.gone).length >= 3, 1200)
  await bot.ticks(100)
  await bot.cmd('gamerule randomTickSpeed 3')
  await bot.cmd('time set noon')
  const turtles = bot.of('turtle').filter((e) => !e.gone)
  return { turtles: turtles.length, babies: turtles.every((e) => e.baby), stoneEggKept: !seen.has(`9 ${g} 6`) }
}

// A pool walled in, so nothing swims off, with a dry floor beside it.
async function pond(bot, x, z) {
  const g = bot.state.ground
  await bot.cmd(`fill ${x - 1} ${g} ${z - 1} ${x + 4} ${g + 1} ${z + 4} minecraft:glass`, 400)
  await bot.cmd(`fill ${x} ${g} ${z} ${x + 3} ${g + 1} ${z + 3} minecraft:air`, 400)
  await bot.cmd(`fill ${x} ${g - 1} ${z} ${x + 3} ${g - 1} ${z + 1} minecraft:water`, 400)
}

async function breeding(bot, seen) {
  const g = bot.state.ground
  await bot.cmd('kill @e[type=!player]', 800)
  await pond(bot, -10, 4)
  const frogs = [await bot.summon('frog', -9.5, g, 6.5), await bot.summon('frog', -8.5, g, 6.5)]
  await bot.cmd('gamemode creative MobBot', 300)
  // By command: vanilla drops a claimed jump this far as moving too quickly.
  await bot.goto(-9, 6.5)
  await bot.hold('slime_ball')
  for (const frog of frogs) { bot.interact(frog); await bot.ticks(5) }
  await bot.goto(0.5, 0.5)
  await bot.hold(null)
  const hearts = bot.events.filter((e) => e.kind === 'status' && e.value === 18).length
  process.stderr.write(`frogs fed, hearts ${hearts}, at ${frogs.map((f) => `${f.x.toFixed(1)} ${f.y.toFixed(1)} ${f.z.toFixed(1)}`)}\n`)
  const laid = !!(await bot.until(() => [...seen.values()].some((s) => isBlock(bot, 'frogspawn', s)), 6000))
  // What it lays would hatch into the counts of the hatching pond.
  await bot.cmd(`fill -10 ${g - 1} 4 -7 ${g} 7 minecraft:stone`, 500)
  await bot.cmd('kill @e[type=!player]', 800)
  return { laid }
}

async function hatching(bot) {
  const g = bot.state.ground
  await pond(bot, -10, -10)
  await bot.cmd(`setblock -9 ${g} -10 minecraft:frogspawn`, 500)
  const alive = () => bot.of('tadpole').filter((e) => !e.gone)
  await bot.until(() => alive().length > 0, HATCH_LIMIT)
  await bot.ticks(40)
  const count = alive().length
  const tadpole = alive()[0]
  if (!tadpole) return { hatched: false, grown: false }
  await bot.cmd('gamemode creative MobBot', 300)
  await bot.hold('slime_ball')
  const frogs = new Set(bot.of('frog').map((e) => e.id))
  await bot.goto(-8, -8)
  for (let i = 0; i < FEEDS && !tadpole.gone; i++) {
    bot.interact(tadpole)
    await bot.ticks(3)
  }
  process.stderr.write(`tadpole at ${tadpole.x.toFixed(1)} ${tadpole.y.toFixed(1)} ${tadpole.z.toFixed(1)} gone ${tadpole.gone}\n`)
  const grown = !!(await bot.until(() => tadpole.gone && bot.of('frog').some((e) => !frogs.has(e.id)), 600))
  return { hatched: count >= 2 && count <= 5, grown }
}

run(async (bot, facts) => {
  await bot.cmd('difficulty easy')
  await bot.cmd('gamerule doMobSpawning false')
  await bot.cmd('gamerule doDaylightCycle false')
  await bot.cmd('gamerule doWeatherCycle false')
  await reset(bot)
  await bot.cmd('time set noon')
  const held = hand(bot)
  const seen = blocks(bot)
  // A comma list of parts runs only those.
  const only = process.argv[4] ? process.argv[4].split(',') : null
  const wanted = (part) => !only || only.includes(part)
  if (wanted('buckets')) for (const species of BUCKETABLE) facts[species] = await bucket(bot, held, species)
  if (wanted('eggs')) facts.eggs = await turtleEggs(bot, seen)
  seen.clear()
  if (wanted('frogs')) facts.frogs = await breeding(bot, seen)
  if (wanted('spawn')) facts.spawn = await hatching(bot)
}, 1800000)
