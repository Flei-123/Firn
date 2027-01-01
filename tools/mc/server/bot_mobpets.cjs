'use strict'
// Wolf, cat, ocelot, rabbit, fox and the golems. `node bot_mobpets.cjs host port [scenario]`.
const { run } = require('./mob_kit.cjs')
const { watch, reset, hurtWithin, summonAt } = require('./mob_watch.cjs')

const STATUS_TAMED = 7
const STATUS_TRUSTS = 41
const FEED_TRIES = 60
const FACE_UP = 1

const has = (seen, e, status) => (seen.status.get(e.id) || new Set()).has(status)
const distance = (a, b) => Math.hypot(a.x - b.x, a.z - b.z)

// Hands the item over until the mob answers with `status`; the bot walks after it.
async function winOver(bot, seen, e, item, status) {
  for (let i = 0; i < FEED_TRIES && !has(seen, e, status); i++) {
    await bot.hold(item)
    await bot.stand(e.x - 1.5, bot.state.ground, e.z, -90)
    bot.interact(e)
    await bot.ticks(5)
  }
  return has(seen, e, status)
}

async function wildWolf(bot) {
  const e = await summonAt(bot, 'wolf', 2.5, 0.5)
  const got = { health: e.health }
  await bot.cmd('gamemode survival MobBot', 200)
  got.attacksUnprovoked = await hurtWithin(bot, 60)
  await bot.cmd('effect give MobBot minecraft:resistance 60 3', 100)
  await bot.stand(e.x - 1.5, bot.state.ground, e.z, -90)
  bot.attack(e)
  got.attacksWhenHit = await hurtWithin(bot, 200)
  return got
}

async function hunter(bot) {
  await summonAt(bot, 'wolf', 2.5, 0.5)
  const sheep = await summonAt(bot, 'sheep', 7.5, 0.5)
  return { huntsSheep: !!(await bot.until(() => bot.dead(sheep) || sheep.health < 8, 600)) }
}

async function pet(bot, seen) {
  const e = await summonAt(bot, 'wolf', 2.5, 0.5)
  const got = { tamed: await winOver(bot, seen, e, 'bone', STATUS_TAMED) }
  await bot.ticks(10)
  got.health = e.health
  await bot.goto(-9, -9)
  await bot.ticks(100)
  got.staysWhileSitting = distance(e, bot.state.pos) > 8
  await bot.goto(e.x - 1.5, e.z)
  await bot.hold(null)
  bot.interact(e)
  await bot.ticks(10)
  await bot.goto(-11, -11)
  got.followsWhenUp = !!(await bot.until(() => distance(e, bot.state.pos) < 7, 300))
  return got
}

async function cat(bot, seen) {
  await bot.hold('cod')
  const e = await summonAt(bot, 'cat', 2.5, 0.5)
  return { health: e.health, tamed: await winOver(bot, seen, e, 'cod', STATUS_TAMED) }
}

// An ocelot only takes fish from somebody who stands still long enough for it to come up.
async function ocelot(bot, seen) {
  await bot.hold('cod')
  const e = await summonAt(bot, 'ocelot', 4.5, 0.5)
  for (let i = 0; i < FEED_TRIES && !has(seen, e, STATUS_TRUSTS); i++) {
    await bot.until(() => distance(e, bot.state.pos) < 2.8, 100)
    await bot.hold('cod')
    bot.interact(e)
    await bot.ticks(10)
  }
  return { health: e.health, trusts: has(seen, e, STATUS_TRUSTS) }
}

async function creeperAndCat(bot) {
  const feline = await summonAt(bot, 'cat', 2.5, 0.5)
  const creeper = await summonAt(bot, 'creeper', 4.5, 0.5)
  return { creeperKeepsOff: !!(await bot.until(() => distance(feline, creeper) > 5, 300)) }
}

async function timid(bot, species) {
  const e = await summonAt(bot, species, 3.5, 0.5)
  const got = { health: e.health }
  await bot.cmd('gamemode survival MobBot', 200)
  got.runs = !!(await bot.until(() => distance(e, bot.state.pos) > 7, 400))
  return got
}

async function snowGolem(bot) {
  const e = await summonAt(bot, 'snow_golem', 2.5, 0.5)
  const got = { health: e.health }
  const balls = bot.of('snowball').length
  await summonAt(bot, 'zombie', 9.5, 0.5)
  got.throws = !!(await bot.until(() => bot.of('snowball').length > balls, 400))
  return got
}

// Sets `item` on top of the block at (x, y, z) the way a player does.
async function place(bot, item, x, y, z) {
  await bot.hold(item)
  await bot.stand(x - 1.5, bot.state.ground, z + 0.5, -90)
  bot.client.write('block_place', { hand: 0, location: { x, y, z }, direction: FACE_UP, cursorX: 0.5, cursorY: 1, cursorZ: 0.5, insideBlock: false, sequence: 1 })
  await bot.ticks(20)
}

async function built(bot) {
  const g = bot.state.ground
  await bot.cmd(`fill 3 ${g} 0 3 ${g + 1} 0 minecraft:snow_block`, 400)
  const snow = bot.of('snow_golem').length
  await place(bot, 'carved_pumpkin', 3, g + 1, 0)
  const got = { snowGolem: !!(await bot.until(() => bot.of('snow_golem').length > snow, 60)) }
  await reset(bot)
  await bot.cmd(`setblock 3 ${g} 0 minecraft:iron_block`, 300)
  await bot.cmd(`fill 3 ${g + 1} -1 3 ${g + 1} 1 minecraft:iron_block`, 300)
  const iron = bot.of('iron_golem').length
  await place(bot, 'carved_pumpkin', 3, g + 1, 0)
  got.ironGolem = !!(await bot.until(() => bot.of('iron_golem').length > iron, 60))
  return got
}

const SCENARIOS = {
  wildWolf, hunter, pet, cat, ocelot, creeperAndCat, snowGolem, built,
  rabbit: (bot) => timid(bot, 'rabbit'), fox: (bot) => timid(bot, 'fox'),
}

run(async (bot, facts) => {
  const only = process.argv[4]
  const seen = watch(bot)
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
