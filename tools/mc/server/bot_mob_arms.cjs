'use strict'
// Projectiles and the armed species on a flat world: bow, snowball, egg, skeleton, creeper, spider, golem and villager.
// Prints the measurements; check_mob_arms.cjs judges them.
const { run } = require('./mob_kit.cjs')

const Y = -60
const EAST = -90
const EGGS = 80
const SNOWBALL_TRIES = 5

const item = (bot, name, count) => ({ present: true, itemId: bot.data.itemsByName[name].id, itemCount: count })

// Hotbar: 0 the weapon in hand, 1 arrows.
async function arm(bot, name, count = 1) {
  bot.client.write('set_creative_slot', { slot: 36, item: item(bot, name, count) })
  bot.client.write('held_item_slot', { slotId: 0 })
  await bot.sleep(200)
}

const use = (bot) => bot.client.write('use_item', { hand: 0, sequence: 0 })
const release = (bot) => bot.client.write('block_dig', { status: 5, location: { x: 0, y: 0, z: 0 }, face: 0, sequence: 0 })

async function look(bot, x, z, yaw, pitch) {
  await bot.cmd(`tp MobBot ${x} ${Y} ${z}`, 400)
  bot.client.write('position_look', { x, y: Y, z, yaw, pitch, onGround: true })
  await bot.sleep(100)
}

// Back in survival with full health, so that every damage is measured from 20.
async function survive(bot) {
  await bot.cmd('effect give MobBot minecraft:instant_health 1 10', 300)
  await bot.cmd('gamemode survival', 500)
  await bot.ticks(100)
}

async function clear(bot) {
  await bot.cmd('gamemode creative', 300)
  await arm(bot, 'netherite_sword')
  for (const species of ['pig', 'zombie', 'skeleton', 'creeper', 'spider', 'iron_golem', 'villager']) {
    for (const mob of bot.of(species)) {
      if (bot.dead(mob)) continue
      await bot.goto(mob.x, mob.z)
      await bot.kill(mob)
    }
  }
}

async function shootPig(bot, x, z, distance, pitch, drawn) {
  await look(bot, x, z, EAST, pitch)
  const mark = bot.mark()
  use(bot)
  // The pig comes once the bow is drawn, before it can wander off.
  await bot.ticks(drawn - 2)
  const pig = await bot.summon('pig', x + distance, Y, z)
  release(bot)
  await bot.ticks(30)
  const health = bot.since(mark, 'health', pig.id).map((e) => e.value)
  return health.length ? 10 - Math.min(...health) : 0
}

async function bow(bot, facts) {
  await arm(bot, 'bow')
  bot.client.write('set_creative_slot', { slot: 37, item: item(bot, 'arrow', 32) })
  await bot.cmd('gamemode survival', 500)
  facts.full = []
  for (let i = 0; i < 4; i++) facts.full.push(await shootPig(bot, 0.5, 10.5 + i * 6, 5, 9, 25))
  facts.half = []
  for (let i = 0; i < 3; i++) facts.half.push(await shootPig(bot, 20.5, 10.5 + i * 6, 4, 9, 10))
  // Into the ground, then walk over to it.
  await look(bot, 0.5, -10.5, EAST, 30)
  const known = new Set(bot.of('arrow').map((e) => e.id))
  use(bot)
  await bot.ticks(8)
  release(bot)
  await bot.ticks(40)
  const arrow = bot.of('arrow').find((e) => !known.has(e.id))
  facts.stuck = !!arrow && !arrow.gone
  if (arrow) {
    const mark = bot.mark()
    await bot.cmd(`tp MobBot ${arrow.x.toFixed(2)} ${Y} ${arrow.z.toFixed(2)}`, 1200)
    facts.collected = bot.since(mark, 'collect', arrow.id).length > 0
  }
}

async function snowball(bot, facts) {
  await look(bot, 0.5, -20.5, EAST, 15)
  await arm(bot, 'snowball', 16)
  facts.shoved = false
  // A pig may stroll out of the line of fire, so a miss gets another pig.
  for (let i = 0; i < SNOWBALL_TRIES && !facts.shoved; i++) {
    const pig = await bot.summon('pig', 4.5, Y, -20.5)
    const mark = bot.mark()
    use(bot)
    await bot.ticks(10)
    facts.shoved = bot.since(mark, 'velocity', pig.id).some((e) => e.value.x > 0)
  }
}

async function eggs(bot, facts) {
  // A wall of stone to break them on.
  await bot.cmd(`fill 4 ${Y} -32 4 ${Y + 3} -28 minecraft:stone`, 500)
  await look(bot, 0.5, -30.5, EAST, 0)
  await arm(bot, 'egg', 16)
  const known = new Set(bot.of('chicken').map((e) => e.id))
  for (let i = 0; i < EGGS; i++) {
    if (i % 16 === 0) await arm(bot, 'egg', 16)
    use(bot)
    await bot.ticks(3)
  }
  await bot.ticks(20)
  facts.chicks = bot.of('chicken').filter((e) => !known.has(e.id)).length
}

async function skeleton(bot, facts) {
  await look(bot, 0.5, 40.5, EAST, 0)
  await survive(bot)
  const known = new Set(bot.of('arrow').map((e) => e.id))
  const mark = bot.mark()
  const archer = await bot.summon('skeleton', 10.5, Y, 40.5)
  const born = []
  const hurt = () => bot.since(mark, 'own_health').some((e) => e.value < 20)
  const end = bot.now() + 600
  // About every second arrow misses at this range, so shoot on until one has hit.
  while (bot.now() < end && !(born.length >= 4 && hurt())) {
    for (const a of bot.of('arrow')) {
      if (!known.has(a.id)) { known.add(a.id); born.push(bot.now()) }
    }
    await bot.sleep(50)
  }
  await bot.ticks(30)
  const health = [20, ...bot.since(mark, 'own_health').map((e) => e.value)]
  facts.skeleton = {
    gaps: born.slice(1).map((t, i) => t - born[i]),
    hits: health.slice(1).map((h, i) => health[i] - h).filter((lost) => lost > 0),
    distance: Math.hypot(archer.x - 0.5, archer.z - 40.5),
  }
}

async function blast(bot, z) {
  await bot.cmd('gamemode creative', 500)
  await look(bot, 0.5, z, EAST, 0)
  await survive(bot)
  const mark = bot.mark()
  const creeper = await bot.summon('creeper', 2.9, Y, z)
  const born = bot.now()
  await bot.until(() => bot.since(mark, 'explosion').length > 0, 200)
  const boom = bot.since(mark, 'explosion')[0]
  await bot.ticks(10)
  const health = [20, ...bot.since(mark, 'own_health').map((e) => e.value)]
  return { fuse: boom ? boom.tick - born : -1, blocks: boom ? boom.value.blocks : -1, lost: 20 - Math.min(...health), gone: bot.dead(creeper) }
}

async function creeper(bot, facts) {
  facts.blast = await blast(bot, 60.5)
  await bot.cmd('gamerule mobGriefing false')
  facts.tame = await blast(bot, 80.5)
  await bot.cmd('gamerule mobGriefing true')
}

async function spiderBite(bot, z, limit) {
  await bot.cmd('gamemode creative', 500)
  await look(bot, 0.5, z, EAST, 0)
  await survive(bot)
  const mark = bot.mark()
  await bot.summon('spider', 5.5, Y, z)
  await bot.until(() => bot.since(mark, 'own_health').some((e) => e.value < 20), limit)
  const low = bot.since(mark, 'own_health').map((e) => e.value).filter((v) => v < 20)
  return low.length ? 20 - low[0] : 0
}

async function spider(bot, facts) {
  facts.spiderNight = await spiderBite(bot, 100.5, 200)
  await clear(bot)
  await bot.cmd('time set noon')
  facts.spiderDay = await spiderBite(bot, 120.5, 100)
  await clear(bot)
  await bot.cmd('time set midnight')
}

async function golem(bot, facts) {
  await look(bot, -10.5, 0.5, EAST, 0)
  const guard = await bot.summon('iron_golem', -4.5, Y, 0.5)
  const zombie = await bot.summon('zombie', 0.5, Y, 0.5)
  facts.golem = { killed: !!(await bot.until(() => bot.dead(zombie), 400)), guard: !bot.dead(guard) }
  await bot.cmd('gamemode creative', 300)
}

async function villager(bot, facts) {
  await clear(bot)
  await look(bot, -20.5, 20.5, EAST, 0)
  const folk = await bot.summon('villager', -12.5, Y, 20.5)
  const zombie = await bot.summon('zombie', -8.5, Y, 20.5)
  // The zombie closes in while the villager keeps running from it.
  const start = { x: folk.x, z: folk.z, zombieX: zombie.x, zombieZ: zombie.z }
  await bot.ticks(100)
  // "followed" is how much closer the zombie came to where the villager is now.
  const far = (x, z) => Math.hypot(folk.x - x, folk.z - z)
  facts.villager = { fled: far(start.x, start.z), followed: far(start.zombieX, start.zombieZ) - far(zombie.x, zombie.z) }
}

run(async (bot, facts) => {
  bot.state.ground = Y
  for (const c of ['gamerule doMobSpawning false', 'gamerule doDaylightCycle false', 'gamerule naturalRegeneration false',
    'gamerule doImmediateRespawn true', 'time set midnight']) await bot.cmd(c)
  for (const part of [bow, snowball, eggs, skeleton, creeper, spider, golem, villager]) {
    await part(bot, facts)
    await clear(bot)
  }
}, 8 * 60 * 1000)
