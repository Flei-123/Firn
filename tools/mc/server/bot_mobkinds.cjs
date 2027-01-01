'use strict'
// Measures the behaviour of single species on one server. `node bot_mobkinds.cjs host port`.
const { run } = require('./mob_kit.cjs')

const WITHER = 20
const HOTBAR_FIRST = 36

function watch(bot) {
  const got = { gear: new Map(), effects: [], hotbar: new Map() }
  bot.client.on('entity_equipment', (d) => {
    for (const e of d.equipments) if (e.slot === 0 && e.item.present) got.gear.set(d.entityId, bot.data.items[e.item.itemId].name)
  })
  bot.client.on('entity_effect', (d) => { if (d.entityId === bot.state.me) got.effects.push(d.effectId) })
  bot.client.on('set_slot', (d) => {
    if (d.slot >= HOTBAR_FIRST && d.item.present) got.hotbar.set(bot.data.items[d.item.itemId].name, true)
  })
  return got
}

async function reset(bot) {
  await bot.cmd('gamemode creative MobBot', 300)
  await bot.cmd('effect clear MobBot')
  await bot.cmd('kill @e[type=!player]', 1500)
  await bot.cmd('kill @e[type=item]', 500)
  await bot.goto(0, 0)
}

// Ticks until the survival bot is hurt, null when nothing happens.
async function hurtWithin(bot, limit) {
  const mark = bot.mark()
  await bot.cmd('effect give MobBot minecraft:instant_health 1 5', 100)
  return !!(await bot.until(() => bot.since(mark, 'own_health').find((ev) => ev.value < 20), limit))
}

async function summonNear(bot, species) {
  const e = await bot.summon(species, 2.5, bot.state.ground, 0.5)
  await bot.ticks(10)
  return e
}

async function fighter(bot, seen, species) {
  await reset(bot)
  const e = await summonNear(bot, species)
  const got = { held: seen.gear.get(e.id) || null, health: e.health }
  seen.effects.length = 0
  await bot.cmd('gamemode survival MobBot', 200)
  got.attacks = await hurtWithin(bot, 100)
  got.withers = seen.effects.includes(WITHER)
  return got
}

async function piglins(bot, seen) {
  await reset(bot)
  const first = await summonNear(bot, 'zombified_piglin')
  await bot.summon('zombified_piglin', 8.5, bot.state.ground, 6.5)
  await bot.ticks(10)
  const got = { held: seen.gear.get(first.id) || null, health: first.health }
  await bot.cmd('gamemode survival MobBot', 200)
  got.attacksUnprovoked = await hurtWithin(bot, 80)
  await bot.cmd('effect give MobBot minecraft:resistance 60 3', 100)
  await approach(bot, first)
  bot.attack(first)
  got.attacksWhenHit = await hurtWithin(bot, 100)
  return got
}

// Next to the mob, wherever it has wandered to.
const approach = (bot, e) => bot.stand(e.x - 1.5, bot.state.ground, e.z, -90)

async function mooshroom(bot, seen) {
  await reset(bot)
  const e = await summonNear(bot, 'mooshroom')
  const got = { health: e.health }
  await bot.hold('bowl')
  seen.hotbar.clear()
  await approach(bot, e)
  bot.interact(e)
  got.stew = !!(await bot.until(() => seen.hotbar.get('mushroom_stew'), 60))
  await bot.cmd('clear MobBot', 300)
  await bot.hold('shears')
  const mark = bot.mark()
  const cows = bot.of('cow').length
  await approach(bot, e)
  bot.interact(e)
  await bot.ticks(40)
  got.becameCow = bot.of('cow').length > cows && bot.dead(e)
  got.dropped = bot.since(mark, 'item').some((ev) => ev.value.name === 'red_mushroom')
  await bot.cmd('clear MobBot', 300)
  return got
}

run(async (bot, facts) => {
  const seen = watch(bot)
  await bot.cmd('gamerule doMobSpawning false')
  await bot.cmd('gamerule doDaylightCycle false')
  await bot.cmd('time set midnight')
  for (const species of ['wither_skeleton', 'endermite']) facts[species] = await fighter(bot, seen, species)
  facts.zombified_piglin = await piglins(bot, seen)
  facts.mooshroom = await mooshroom(bot, seen)
  await reset(bot)
}, 300000)
