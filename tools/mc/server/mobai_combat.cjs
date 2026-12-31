'use strict'
// Fighting scenarios: loot of kills, the attack cooldown, critical hits, the sweep and both knockbacks.

const LOOT_KILLS = 20
const LOOT_SPECIES = ['pig', 'cow', 'chicken', 'sheep', 'zombie']
const TRIALS = 5

const last = (list) => list[list.length - 1]

async function lootOf(bot, species, x, z) {
  const kills = []
  for (let i = 0; i < LOOT_KILLS; i++) {
    const mob = await bot.summon(species, x + 2, bot.state.ground, z)
    await bot.ticks(5)
    const mark = bot.mark()
    if (!await bot.kill(mob)) throw new Error(species + ' survived')
    await bot.ticks(10)
    const items = bot.since(mark, 'item').filter((e) => Math.hypot(e.value.x - mob.x, e.value.z - mob.z) < 4)
    const drops = {}
    for (const { value } of items) drops[value.name] = (drops[value.name] || 0) + value.count
    const xp = [...new Map(bot.since(mark, 'orb').map((e) => [e.id, e.value])).values()].reduce((sum, v) => sum + v, 0)
    kills.push({ drops, xp, baby: !!mob.baby })
  }
  return kills
}

async function loot(bot, facts) {
  await bot.goto(-30, 0)
  await bot.hold('netherite_sword')
  facts.loot = {}
  for (const species of LOOT_SPECIES) facts.loot[species] = await lootOf(bot, species, -30, 0)
}

// Health the mob loses to one click.
async function damageOf(bot, mob) {
  const before = mob.health
  bot.attack(mob)
  await bot.until(() => mob.health !== before, 20)
  return before === undefined ? undefined : Math.round((before - mob.health) * 1000) / 1000
}

async function freshZombie(bot, x, z) {
  const mob = await bot.summon('zombie', x + 2, bot.state.ground, z)
  await bot.ticks(30)
  if (mob.health === undefined) mob.health = 20
  await bot.stand(mob.x - 1.5, bot.state.ground, mob.z, -90)
  return mob
}

async function cooldown(bot, facts) {
  await bot.goto(30, 0)
  await bot.hold('diamond_sword')
  const mob = await freshZombie(bot, 30, 0)
  await bot.ticks(20)
  bot.swing()
  facts.cooldown = { early: await damageOf(bot, mob) }
  await bot.ticks(30)
  await bot.stand(mob.x - 1.5, bot.state.ground, mob.z, -90)
  facts.cooldown.full = await damageOf(bot, mob)
  await bot.kill(mob)
}

async function critical(bot, facts) {
  await bot.goto(30, 10)
  await bot.hold('diamond_sword')
  const mob = await freshZombie(bot, 30, 10)
  await bot.ticks(20)
  const x = mob.x - 1.5
  const y = bot.state.ground
  await bot.stand(x, y + 0.6, mob.z, -90, false)
  await bot.stand(x, y + 1.2, mob.z, -90, false)
  await bot.stand(x, y + 0.8, mob.z, -90, false)
  facts.critical = await damageOf(bot, mob)
  await bot.stand(x, y, mob.z, -90)
  await bot.kill(mob)
}

// Two pigs on one spot: what the neighbour loses when the other is hit, with a charged and with an empty swing.
async function sweepTrial(bot, x, z, charged) {
  const first = await bot.summon('pig', x + 2, bot.state.ground, z)
  const second = await bot.summon('pig', x + 2, bot.state.ground, z)
  await bot.stand(first.x - 1.5, bot.state.ground, first.z, -90)
  await bot.ticks(15)
  const mark = bot.mark()
  if (!charged) bot.swing()
  bot.attack(first)
  await bot.ticks(10)
  const lost = bot.since(mark, 'health', second.id).map((e) => 10 - e.value)
  await bot.kill(first)
  await bot.kill(second)
  return lost.length ? Math.round(last(lost) * 1000) / 1000 : 0
}

async function sweep(bot, facts) {
  await bot.goto(30, -10)
  await bot.hold('diamond_sword')
  facts.sweep = { charged: [], empty: [] }
  for (let i = 0; i < 3; i++) {
    facts.sweep.charged.push(await sweepTrial(bot, 30, -10, true))
    facts.sweep.empty.push(await sweepTrial(bot, 30, -10, false))
  }
}

// Horizontal and upward speed (blocks per tick) the server announces for a hit cow.
async function shove(bot, x, z, sprint) {
  const mob = await bot.summon('cow', x + 2, bot.state.ground, z)
  await bot.ticks(20)
  await bot.stand(mob.x - 2, bot.state.ground, mob.z, -90)
  await bot.hold(sprint ? 'diamond_shovel' : null)
  await bot.ticks(30)
  if (sprint) bot.sprint(true)
  await bot.ticks(2)
  const mark = bot.mark()
  bot.attack(mob)
  await bot.ticks(6)
  if (sprint) bot.sprint(false)
  const speeds = bot.since(mark, 'velocity', mob.id).map((e) => ({ flat: Math.hypot(e.value.x, e.value.z) / 8000, up: e.value.y / 8000 }))
  await bot.hold('netherite_sword')
  await bot.kill(mob)
  return speeds.sort((a, b) => b.flat - a.flat)[0] || { flat: 0, up: 0 }
}

async function knockback(bot, facts) {
  await bot.goto(30, -20)
  facts.knockback = { plain: [], sprint: [] }
  for (let i = 0; i < TRIALS; i++) {
    facts.knockback.plain.push(await shove(bot, 30, -20, false))
    facts.knockback.sprint.push(await shove(bot, 30, -20, true))
  }
}

module.exports = { loot, cooldown, critical, sweep, knockback }
