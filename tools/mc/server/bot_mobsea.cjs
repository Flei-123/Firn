'use strict'
// Dolphin, turtle, axolotl, guardian, elder guardian and the swimming drowned. `node bot_mobsea.cjs host port [scenario]`.
const { run } = require('./mob_kit.cjs')
const { reset, summonAt, hurtWithin } = require('./mob_watch.cjs')

// A glass tank on the floor with water from x0..x1, -r..r, `depth` blocks high.
async function tank(bot, x0, x1, r, depth) {
  const g = bot.state.ground
  await bot.cmd(`fill ${x0 - 1} ${g} ${-r - 1} ${x1 + 1} ${g + depth - 1} ${r + 1} minecraft:glass`, 400)
  await bot.cmd(`fill ${x0} ${g} ${-r} ${x1} ${g + depth - 1} ${r} minecraft:water`, 600)
}

async function inTank(bot, x, z, y = bot.state.ground) {
  await bot.cmd(`tp MobBot ${x} ${y} ${z}`, 400)
  await bot.stand(x, y, z, -90, false)
}

async function survival(bot) {
  await bot.cmd('gamemode survival MobBot', 200)
  await bot.cmd('effect give MobBot minecraft:instant_health 1 5', 100)
}

// The first health value below full, 0 when none came.
async function firstHit(bot, mark, limit) {
  const hit = await bot.until(() => bot.since(mark, 'own_health').find((ev) => ev.value < 20), limit)
  return hit ? Math.round(hit.value * 10) / 10 : 0
}

function moves(bot, e) {
  const start = { x: e.x, y: e.y, z: e.z }
  return bot.until(() => Math.hypot(e.x - start.x, e.y - start.y, e.z - start.z) > 1, 600)
}

function swims(species) {
  return async (bot) => {
    await tank(bot, 4, 10, 3, 5)
    const e = await summonAt(bot, species, 7.5, 0.5)
    const got = { health: e.health, moves: !!(await moves(bot, e)) }
    await bot.ticks(400)
    got.survivesInWater = !bot.dead(e)
    return got
  }
}

function onLand(species, ticks) {
  return async (bot) => {
    const e = await summonAt(bot, species, 4.5, 0.5)
    return { survives: !(await bot.until(() => bot.dead(e), ticks)) }
  }
}

// Vanilla's /summon leaves a dolphin without moisture until it has been in water once, so it is wetted first.
async function dolphinDries(bot) {
  const g = bot.state.ground
  await tank(bot, 4, 6, 1, 2)
  const e = await summonAt(bot, 'dolphin', 5.5, 0.5)
  await bot.ticks(40)
  await bot.cmd(`fill 3 ${g} -2 7 ${g + 1} 2 minecraft:air`, 400)
  return { survivesAtFirst: !(await bot.until(() => bot.dead(e), 1500)), driesOut: !!(await bot.until(() => bot.dead(e), 1800)) }
}

async function dolphinBitesBack(bot) {
  await tank(bot, -1, 6, 2, 3)
  await inTank(bot, 0.5, 0.5)
  const e = await summonAt(bot, 'dolphin', 3.5, 0.5)
  await survival(bot)
  const mark = bot.mark()
  await bot.stand(e.x - 1.5, e.y, e.z, -90, false)
  bot.attack(e)
  await bot.stand(0.5, bot.state.ground, 0.5, -90, false)
  return { bites: (await firstHit(bot, mark, 400)) > 0 }
}

// A turtle pair on sand mates and one of them lays.
async function turtleLays(bot) {
  const g = bot.state.ground
  const egg = bot.data.blocksByName.turtle_egg
  const isEgg = (state) => state >= egg.minStateId && state <= egg.maxStateId
  let laid = false
  bot.client.on('block_change', (d) => { if (isEgg(d.type)) laid = true })
  bot.client.on('multi_block_change', (d) => { for (const r of d.records) if (isEgg(r >> 12)) laid = true })
  await bot.cmd(`fill -8 ${g - 1} -8 8 ${g - 1} 8 minecraft:sand`, 500)
  const pair = [await summonAt(bot, 'turtle', 2.5, 0.5), await summonAt(bot, 'turtle', 3.5, 0.5)]
  await bot.hold('seagrass')
  for (const t of pair) {
    await bot.stand(t.x - 1.5, g, t.z, -90)
    bot.interact(t)
    await bot.ticks(10)
  }
  await bot.stand(-6.5, g, -6.5)
  await bot.hold('stick')
  const got = { lays: !!(await bot.until(() => laid, 2400)) }
  await bot.cmd(`fill -8 ${g - 1} -8 8 ${g - 1} 8 minecraft:grass_block`, 500)
  return got
}

async function axolotlHunts(bot) {
  await tank(bot, 4, 8, 1, 2)
  const a = await summonAt(bot, 'axolotl', 5.5, 0.5)
  const cod = await summonAt(bot, 'cod', 7.5, 0.5)
  return { health: a.health, kills: !!(await bot.until(() => bot.dead(cod), 2400)) }
}

async function guardianBeam(bot) {
  await tank(bot, -1, 10, 1, 3)
  await inTank(bot, 0.5, 0.5)
  let targeted = false
  bot.client.on('entity_metadata', (d) => { if (d.metadata.some((m) => m.key === 17 && m.value === bot.state.me)) targeted = true })
  const e = await summonAt(bot, 'guardian', 9.5, 0.5)
  await survival(bot)
  const mark = bot.mark()
  const health = e.health
  const left = await firstHit(bot, mark, 600)
  return { health, targetsMe: targeted, healthAfterBeam: left }
}

// Boxed into one block it cannot swim, so its spikes are out.
async function guardianThorns(bot) {
  const g = bot.state.ground
  await bot.cmd(`fill 3 ${g} -1 5 ${g + 1} 1 minecraft:glass`, 400)
  await bot.cmd(`fill 4 ${g} 0 4 ${g + 1} 0 minecraft:water`, 400)
  const e = await summonAt(bot, 'guardian', 4.5, 0.5)
  await bot.ticks(40)
  await survival(bot)
  await bot.cmd(`tp MobBot 2.5 ${g} 0.5`, 300)
  await bot.stand(2.5, g, 0.5, -90)
  const mark = bot.mark()
  bot.attack(e)
  return { healthAfterHit: await firstHit(bot, mark, 100) }
}

// Glass hides the player, so only the curse reaches him.
async function elderCurses(bot) {
  await tank(bot, 7, 9, 1, 3)
  const seen = { amplifier: -1, event: false }
  bot.client.on('entity_effect', (d) => { if (d.entityId === bot.state.me && d.effectId === 4) seen.amplifier = d.amplifier })
  bot.client.on('game_state_change', (d) => { if (String(d.reason) === '10' || /guardian/i.test(String(d.reason))) seen.event = true })
  const e = await summonAt(bot, 'elder_guardian', 8.5, 0.5)
  await survival(bot)
  await bot.until(() => seen.amplifier >= 0, 1500)
  await bot.ticks(10)
  return { health: e.health, fatigueAmplifier: seen.amplifier, event: seen.event }
}

async function drownedSwims(bot) {
  await tank(bot, -2, 4, 2, 5)
  const top = bot.state.ground + 3
  await inTank(bot, 0.5, 0.5, top)
  await summonAt(bot, 'drowned', 2.5, 0.5)
  await survival(bot)
  return { reachesMe: await hurtWithin(bot, 600) }
}

const SCENARIOS = {
  dolphinSwims: swims('dolphin'), turtleSwims: swims('turtle'), axolotlSwims: swims('axolotl'), guardianSwims: swims('guardian'),
  turtleOnLand: onLand('turtle', 500), axolotlOnLand: onLand('axolotl', 800), guardianOnLand: onLand('guardian', 500),
  dolphinDries, dolphinBitesBack, turtleLays, axolotlHunts, guardianBeam, guardianThorns, elderCurses, drownedSwims,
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
}, 1200000)
