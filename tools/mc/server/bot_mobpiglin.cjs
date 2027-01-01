'use strict'
// Piglin (gold, barter), brute, hoglin, zoglin, strider. `node bot_mobpiglin.cjs host port [scenario]`.
const { run } = require('./mob_kit.cjs')
const { reset, hurtWithin, summonAt } = require('./mob_watch.cjs')

const BOOTS_SLOT = 8
const HOTBAR_SLOT = 36
const BABY_META = { piglin: 17, hoglin: 17 }

function metaLog(bot) {
  const seen = new Map()
  bot.client.on('entity_metadata', (d) => {
    for (const m of d.metadata) seen.set(`${d.entityId}:${m.key}`, m.value)
  })
  const offhand = new Map()
  bot.client.on('entity_equipment', (d) => {
    for (const e of d.equipments) if (e.slot === 1 && e.item.present) offhand.set(d.entityId, bot.data.items[e.item.itemId].name)
  })
  return { value: (e, key) => seen.get(`${e.id}:${key}`), offhand: (e) => offhand.get(e.id) }
}

// Babies neither fight nor barter, so ask again until the summoned one is grown.
async function grown(bot, saw, species, x, z) {
  for (let i = 0; i < 20; i++) {
    const e = await summonAt(bot, species, x, z)
    if (saw.value(e, BABY_META[species]) !== true) return e
    await bot.cmd(`kill @e[type=${species}]`, 800)
  }
  throw new Error(`only baby ${species}`)
}

function give(bot, slot, item, count = 1) {
  bot.client.write('set_creative_slot', { slot, item: item ? { present: true, itemId: bot.data.itemsByName[item].id, itemCount: count } : { present: false } })
}

async function piglinAttacks(bot, saw) {
  const e = await grown(bot, saw, 'piglin', 4.5, 0.5)
  await bot.cmd('gamemode survival MobBot', 200)
  return { health: e.health, attacksWithoutGold: await hurtWithin(bot, 200) }
}

async function piglinBarter(bot, saw) {
  give(bot, BOOTS_SLOT, 'golden_boots')
  give(bot, HOTBAR_SLOT, 'gold_ingot', 4)
  bot.client.write('held_item_slot', { slotId: 0 })
  await bot.ticks(5)
  await bot.cmd('gamemode survival MobBot', 200)
  const e = await grown(bot, saw, 'piglin', 2.5, 0.5)
  const got = { ignoresGoldWearer: !(await hurtWithin(bot, 40)) }
  const items = bot.of('item').length
  await bot.stand(e.x - 2, bot.state.ground, e.z, -90)
  bot.interact(e)
  got.holdsIngot = !!(await bot.until(() => saw.offhand(e) === 'gold_ingot', 40))
  got.paysLater = !(await bot.until(() => bot.of('item').length > items, 60))
  got.pays = !!(await bot.until(() => bot.of('item').length > items, 120))
  await bot.cmd('gamemode creative MobBot', 200)
  give(bot, BOOTS_SLOT)
  give(bot, HOTBAR_SLOT)
  return got
}

async function piglinTurns(bot, saw) {
  await grown(bot, saw, 'piglin', 4.5, 0.5)
  const before = bot.of('zombified_piglin').length
  const early = !!(await bot.until(() => bot.of('zombified_piglin').length > before, 200))
  return { early, zombifies: !!(await bot.until(() => bot.of('zombified_piglin').length > before, 300)) }
}

async function brute(bot) {
  give(bot, BOOTS_SLOT, 'golden_boots')
  await bot.ticks(5)
  const e = await summonAt(bot, 'piglin_brute', 4.5, 0.5)
  await bot.cmd('gamemode survival MobBot', 200)
  const got = { health: e.health, attacksDespiteGold: await hurtWithin(bot, 200) }
  await bot.cmd('gamemode creative MobBot', 200)
  give(bot, BOOTS_SLOT)
  return got
}

async function hoglin(bot, saw) {
  const e = await grown(bot, saw, 'hoglin', 4.5, 0.5)
  await bot.cmd('gamemode survival MobBot', 200)
  const got = { health: e.health, attacks: await hurtWithin(bot, 200) }
  await bot.cmd('gamemode creative MobBot', 200)
  got.turnsZoglin = !!(await bot.until(() => bot.of('zoglin').find((z) => !z.gone), 400))
  return got
}

async function zoglin(bot) {
  const g = bot.state.ground
  await bot.cmd(`fill 3 ${g} -2 9 ${g + 1} 2 minecraft:glass`, 400)
  await bot.cmd(`fill 4 ${g} -1 8 ${g + 1} 1 minecraft:air`, 400)
  const cow = await summonAt(bot, 'cow', 4.5, 0.5)
  const e = await summonAt(bot, 'zoglin', 7.5, 0.5)
  return { health: e.health, hurtsCows: !!(await bot.until(() => bot.dead(cow) || cow.health < 10, 400)) }
}

async function strider(bot, saw) {
  const e = await summonAt(bot, 'strider', 4.5, 0.5)
  await bot.cmd('gamemode survival MobBot', 200)
  const got = { health: e.health, peaceful: !(await hurtWithin(bot, 60)), shiversOnLand: !!(await bot.until(() => saw.value(e, 18) === true, 100)) }
  await bot.cmd('gamemode creative MobBot', 200)
  return got
}

async function striderLava(bot, saw) {
  const g = bot.state.ground
  await bot.cmd(`fill 3 ${g} -3 9 ${g + 2} 3 minecraft:glass`, 400)
  await bot.cmd(`fill 4 ${g} -2 8 ${g} 2 minecraft:lava`, 400)
  await bot.cmd(`fill 4 ${g + 1} -2 8 ${g + 2} 2 minecraft:air`, 400)
  const e = await summonAt(bot, 'strider', 6.5, 0.5)
  await bot.ticks(100)
  const got = { alive: !bot.dead(e), staysOnTop: Math.abs(e.y - (g + 0.5)) < 0.3, warm: saw.value(e, 18) !== true }
  await bot.cmd(`fill 4 ${g} -2 8 ${g + 2} 2 minecraft:water`, 400)
  got.waterKills = !!(await bot.until(() => bot.dead(e), 600))
  return got
}

const SCENARIOS = { piglinAttacks, piglinBarter, piglinTurns, brute, hoglin, zoglin, strider, striderLava }

run(async (bot, facts) => {
  const only = process.argv[4]
  const saw = metaLog(bot)
  await bot.cmd('difficulty hard')
  await bot.cmd('gamerule doMobSpawning false')
  await bot.cmd('gamerule doDaylightCycle false')
  await bot.cmd('gamerule doWeatherCycle false')
  for (const [name, scenario] of Object.entries(SCENARIOS)) {
    if (only && name !== only) continue
    await reset(bot)
    facts[name] = await scenario(bot, saw)
  }
  await reset(bot)
}, 600000)
