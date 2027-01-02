'use strict'
// Status effects on mobs and players: health, synced flags and particle colour, hidden effects, melee, thrown potions and the
// witch. `node bot_effects.cjs host port [scenario]`, judged by mob_judge.cjs.
const { run } = require('./mob_kit.cjs')
const { reset, summonAt } = require('./mob_watch.cjs')

const KEY_FLAGS = 0
const KEY_COLOR = 10
const FLAG_INVISIBLE = 32
const FLAG_GLOWING = 64

const meta = new Map()
const sounds = []

function listen(bot) {
  bot.client.on('entity_metadata', (d) => {
    const own = meta.get(d.entityId) || meta.set(d.entityId, {}).get(d.entityId)
    for (const m of d.metadata) own[m.key] = m.value
  })
  const heard = (d) => sounds.push(d.soundId !== undefined ? d.soundId : d.sound && (d.sound.soundId || d.sound.data && d.sound.data.soundName))
  bot.client.on('sound_effect', heard)
}

const value = (id, key) => (meta.get(id) || {})[key] || 0
const flag = (id, bit) => (value(id, KEY_FLAGS) & bit) !== 0
const health = (e) => Math.round(e.health * 10) / 10

async function give(bot, species, effect, seconds, amplifier = 0, after = 200) {
  await bot.cmd(`effect give @e[type=minecraft:${species}] minecraft:${effect} ${seconds} ${amplifier}`, after)
}

// One effect on one mob, looked at while it runs and after it ran out.
function onMob(species, effect, seconds, amplifier) {
  return async (bot) => {
    const e = await summonAt(bot, species, 4.5, 0.5)
    await bot.cmd('time set midnight')
    await give(bot, species, effect, seconds, amplifier)
    await bot.ticks(20)
    const got = { color: value(e.id, KEY_COLOR) }
    await bot.ticks(seconds * 20 + 20)
    got.health = health(e)
    got.alive = !bot.dead(e)
    got.colorAfter = value(e.id, KEY_COLOR)
    return got
  }
}

async function flags(bot) {
  const e = await summonAt(bot, 'cow', 4.5, 0.5)
  await give(bot, 'cow', 'invisibility', 30)
  await give(bot, 'cow', 'glowing', 30)
  await bot.ticks(10)
  const got = { invisible: flag(e.id, FLAG_INVISIBLE), glowing: flag(e.id, FLAG_GLOWING), color: value(e.id, KEY_COLOR) }
  await bot.cmd('effect clear @e[type=minecraft:cow]', 300)
  await bot.ticks(10)
  return { ...got, cleared: !flag(e.id, FLAG_INVISIBLE) && !flag(e.id, FLAG_GLOWING), colorCleared: value(e.id, KEY_COLOR) }
}

// A short strong effect over a long weak one: the weak one returns.
async function hidden(bot) {
  const seen = []
  const note = (d) => { if (d.effectId === 1) seen.push({ amplifier: d.amplifier, seconds: Math.round(d.duration / 20) }) }
  bot.client.on('entity_effect', note)
  await bot.cmd('effect give MobBot minecraft:speed 30 0')
  await bot.cmd('effect give MobBot minecraft:speed 3 1')
  await bot.ticks(100)
  bot.client.removeListener('entity_effect', note)
  await bot.cmd('effect clear MobBot')
  const last = seen[seen.length - 1] || {}
  return { amplifiers: seen.map((s) => s.amplifier).join(), left: last.seconds >= 24 && last.seconds <= 28 }
}

function melee(effect, amplifier) {
  return async (bot) => {
    const e = await summonAt(bot, 'cow', 2.5, 0.5)
    await bot.cmd(`effect give MobBot minecraft:${effect} 30 ${amplifier}`)
    await bot.hold(null)
    await bot.stand(1.0, bot.state.ground, 0.5, -90)
    await bot.ticks(30)
    bot.attack(e)
    await bot.ticks(20)
    await bot.cmd('effect clear MobBot')
    return { health: health(e) }
  }
}

async function rooted(bot) {
  const e = await summonAt(bot, 'zombie', 8.5, 0.5)
  await give(bot, 'zombie', 'slowness', 60, 6)
  await bot.cmd('gamemode survival MobBot')
  await bot.ticks(20)
  const x = e.x
  const z = e.z
  await bot.ticks(100)
  return { stays: Math.hypot(e.x - x, e.z - z) < 0.6 }
}

function thrown(item, potion) {
  return async (bot) => {
    const e = await summonAt(bot, 'cow', 1.5, 0.5)
    await bot.hold(null)
    const nbt = { type: 'compound', name: '', value: { Potion: { type: 'string', value: `minecraft:${potion}` } } }
    bot.client.write('set_creative_slot', { slot: 36, item: { present: true, itemId: bot.data.itemsByName[item].id, itemCount: 1, nbtData: nbt } })
    await bot.stand(0.5, bot.state.ground, 0.5, -90)
    await bot.ticks(10)
    const before = sounds.length
    const clouds = bot.of('area_effect_cloud').length
    bot.client.write('look', { yaw: -90, pitch: 80, onGround: true })
    bot.client.write('use_item', { hand: 0 })
    await bot.ticks(60)
    return { color: value(e.id, KEY_COLOR), sound: sounds.slice(before).filter((s) => s !== undefined).length > 0,
      cloud: bot.of('area_effect_cloud').length > clouds }
  }
}

// Health boost raises the player's maximum (attribute and healing) and cuts health back when it ends.
async function healthBoost(bot) {
  let health = 0
  let max = []
  const onHealth = (d) => { health = d.health }
  const onAttributes = (d) => {
    for (const p of d.properties) {
      if (p.name === 'minecraft:generic.max_health') max.push(p.value + p.modifiers.reduce((a, m) => a + m.amount, 0))
    }
  }
  bot.client.on('update_health', onHealth)
  bot.client.on('entity_update_attributes', onAttributes)
  await bot.cmd('gamemode survival MobBot')
  await bot.cmd('effect give MobBot minecraft:health_boost 60 1')
  await bot.cmd('effect give MobBot minecraft:instant_health 1 2')
  await bot.ticks(20)
  const got = { boosted: health, max: max[max.length - 1] }
  await bot.cmd('effect clear MobBot')
  await bot.ticks(20)
  bot.client.removeListener('update_health', onHealth)
  bot.client.removeListener('entity_update_attributes', onAttributes)
  return { ...got, after: health, maxAfter: max[max.length - 1] }
}

async function witchHeals(bot) {
  const e = await summonAt(bot, 'witch', 5.5, 0.5)
  await give(bot, 'witch', 'instant_damage', 1, 1)
  await bot.ticks(20)
  const hurt = health(e)
  return { hurt: hurt < 26, heals: !!(await bot.until(() => e.health > hurt, 900)) }
}

const SCENARIOS = {
  poisonCow: onMob('cow', 'poison', 5, 1),
  poisonNeverKills: onMob('chicken', 'poison', 10, 2),
  witherKills: onMob('cow', 'wither', 20, 2),
  resistance: async (bot) => {
    const e = await summonAt(bot, 'cow', 4.5, 0.5)
    await give(bot, 'cow', 'resistance', 30, 3)
    await give(bot, 'cow', 'instant_damage', 1, 0)
    await bot.ticks(20)
    return { health: health(e) }
  },
  undeadHarmedByHealing: onMob('zombie', 'instant_health', 1, 0),
  undeadImmuneToPoison: onMob('zombie', 'poison', 5, 1),
  spiderImmuneToPoison: onMob('spider', 'poison', 5, 1),
  witherSkeletonImmune: onMob('wither_skeleton', 'wither', 5, 1),
  flags,
  hidden,
  strength: melee('strength', 1),
  weakness: melee('weakness', 0),
  rooted,
  splash: thrown('splash_potion', 'slowness'),
  lingering: thrown('lingering_potion', 'swiftness'),
  witchHeals,
  healthBoost,
}

run(async (bot, facts) => {
  const only = process.argv[4]
  listen(bot)
  await bot.cmd('difficulty hard')
  await bot.cmd('gamerule doMobSpawning false')
  await bot.cmd('gamerule doDaylightCycle false')
  await bot.cmd('gamerule doWeatherCycle false')
  await bot.cmd('gamerule doMobLoot false')
  for (const [name, scenario] of Object.entries(SCENARIOS)) {
    if (only && name !== only) continue
    await reset(bot)
    await bot.cmd('effect clear MobBot')
    facts[name] = await scenario(bot)
  }
  await reset(bot)
}, 900000)
