'use strict'
// Bat, bee, parrot, phantom and allay. `node bot_mobair.cjs host port [scenario,...]`.
const { run } = require('./mob_kit.cjs')
const { reset, summonAt, hurtWithin, watch } = require('./mob_watch.cjs')

const POISON_EFFECT = 19
const STATUS_TAMED = 7

async function survival(bot) {
  await bot.cmd('gamemode survival MobBot', 200)
  await bot.cmd('effect give MobBot minecraft:instant_health 1 5', 100)
}

function distance(a, b) { return Math.hypot(a.x - b.x, a.y - b.y, a.z - b.z) }

function flies(species) {
  return async (bot) => {
    const e = await summonAt(bot, species, 4.5, 0.5)
    const start = { x: e.x, y: e.y, z: e.z }
    const got = { health: e.health, moves: !!(await bot.until(() => distance(e, start) > 1.5, 600)) }
    got.leavesGround = !!(await bot.until(() => e.y > bot.state.ground + 0.5, 600))
    return got
  }
}

async function beeStings(bot) {
  let poisoned = false
  bot.client.on('entity_effect', (d) => { if (d.entityId === bot.state.me && d.effectId === POISON_EFFECT) poisoned = true })
  const e = await summonAt(bot, 'bee', 2.5, 0.5)
  await survival(bot)
  await bot.stand(e.x - 1.5, bot.state.ground, e.z, -90)
  bot.attack(e)
  const got = { poisons: !!(await bot.until(() => poisoned, 400)) }
  await bot.cmd('gamemode creative MobBot', 200)
  got.diesOfIt = !!(await bot.until(() => bot.dead(e), 1500))
  return got
}

// Feeds seeds until it takes to the player; one in ten does.
async function parrotTames(bot) {
  const seen = watch(bot)
  const e = await summonAt(bot, 'parrot', 2.5, 0.5)
  await bot.hold('wheat_seeds')
  const tamed = () => seen.status.get(e.id)?.has(STATUS_TAMED)
  for (let i = 0; i < 80 && !tamed(); i++) {
    await bot.stand(e.x - 1.2, bot.state.ground, e.z, -90)
    bot.interact(e)
    await bot.ticks(6)
  }
  const got = { tamed: !!tamed() }
  // A second click by the owner lets it stand up again.
  await bot.hold('stick')
  await bot.stand(e.x - 1.2, bot.state.ground, e.z, -90)
  bot.interact(e)
  await bot.ticks(10)
  await bot.goto(-10, -10)
  got.follows = !!(await bot.until(() => distance(e, bot.state.pos) < 7, 600))
  return got
}

async function parrotCookie(bot) {
  const e = await summonAt(bot, 'parrot', 2.5, 0.5)
  await bot.hold('cookie')
  await bot.stand(e.x - 1.2, bot.state.ground, e.z, -90)
  bot.interact(e)
  return { dies: !!(await bot.until(() => bot.dead(e), 100)) }
}

async function phantomSwoops(bot) {
  const e = await summonAt(bot, 'phantom', 4.5, 0.5)
  await survival(bot)
  return { health: e.health, hurts: await hurtWithin(bot, 1200) }
}

async function allayFetches(bot) {
  const g = bot.state.ground
  const e = await summonAt(bot, 'allay', 2.5, 0.5)
  await bot.hold('apple')
  await bot.stand(e.x - 1.2, g, e.z, -90)
  const mark = bot.mark()
  bot.interact(e)
  await bot.ticks(10)
  // A second apple is thrown on the ground some way off, then the player leaves it there.
  await bot.goto(8, 6)
  await bot.hold('apple')
  bot.client.write('block_dig', { status: 4, location: { x: 0, y: 0, z: 0 }, face: 0, sequence: 0 })
  await bot.ticks(5)
  await bot.goto(-6, -6)
  const got = { collects: !!(await bot.until(() => bot.since(mark, 'collect').some((ev) => ev.id !== bot.state.me && ev.value === e.id), 600)) }
  await survival(bot)
  // The event is filed under the collected item, its value is the collector.
  got.brings = !!(await bot.until(() => bot.since(mark, 'collect').some((ev) => ev.value === bot.state.me), 900))
  return got
}

const SCENARIOS = {
  batFlies: flies('bat'), beeFlies: flies('bee'), parrotFlies: flies('parrot'), allayFlies: flies('allay'),
  beeStings, parrotTames, parrotCookie, phantomSwoops, allayFetches,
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
