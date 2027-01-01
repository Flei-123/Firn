'use strict'
// Shulker, warden, frog, goat and sniffer. `node bot_mobmisc.cjs host port [scenario,...]`.
const { run } = require('./mob_kit.cjs')
const { reset, summonAt, hurtWithin, watch } = require('./mob_watch.cjs')

const LEVITATION_EFFECT = 25
const DARKNESS_EFFECT = 33
const STATUS_LOVE = 18

async function survival(bot) {
  await bot.cmd('gamemode survival MobBot', 200)
  await bot.cmd('effect give MobBot minecraft:instant_health 1 5', 100)
}

function ownEffect(bot, id) {
  const got = { seen: false }
  bot.client.on('entity_effect', (d) => { if (d.entityId === bot.state.me && d.effectId === id) got.seen = true })
  return got
}

function healthOf(species) {
  return async (bot) => ({ health: (await summonAt(bot, species, 4.5, 0.5)).health })
}

async function shulkerShoots(bot) {
  const lifted = ownEffect(bot, LEVITATION_EFFECT)
  const e = await summonAt(bot, 'shulker', 6.5, 0.5)
  await survival(bot)
  const got = { health: e.health, hurts: await hurtWithin(bot, 600) }
  got.lifts = !!(await bot.until(() => lifted.seen, 100))
  return got
}

async function wardenDarkens(bot) {
  const dark = ownEffect(bot, DARKNESS_EFFECT)
  await summonAt(bot, 'warden', 6.5, 0.5)
  await survival(bot)
  return { darkness: !!(await bot.until(() => dark.seen, 400)) }
}

// Out of its arm's reach on a pillar, only the boom gets to the player.
async function wardenBooms(bot) {
  const g = bot.state.ground
  await bot.cmd(`fill 0 ${g} 0 0 ${g + 4} 0 minecraft:glass`, 400)
  const e = await summonAt(bot, 'warden', 2.5, 0.5)
  await bot.cmd(`tp MobBot 0.5 ${g + 5} 0.5`, 300)
  await bot.stand(0.5, g + 5, 0.5, -90)
  await survival(bot)
  const mark = bot.mark()
  bot.attack(e)
  const hit = await bot.until(() => bot.since(mark, 'own_health').find((ev) => ev.value < 20), 900)
  return { healthAfterBoom: hit ? Math.round(hit.value) : 0 }
}

// Every metadata entry a cat is sent has to carry the type its key stands for.
async function catVariantType(bot) {
  const types = new Map()
  bot.client.on('entity_metadata', (d) => { for (const m of d.metadata) types.set(`${d.entityId}:${m.key}`, String(m.type)) })
  const cats = []
  for (let i = 0; i < 6; i++) cats.push(await summonAt(bot, 'cat', 2.5 + i, 0.5))
  const sent = cats.flatMap((c) => [...types].filter(([k]) => k === `${c.id}:19`).map(([, t]) => t))
  return { variantSent: sent.length > 0, variantTyped: sent.every((t) => t === 'cat_variant') }
}

// The bucket is taken in creative mode and used in survival, so only the click can turn it into milk.
async function goatMilked(bot) {
  let milk = false
  const id = bot.data.itemsByName.milk_bucket.id
  bot.client.on('set_slot', (d) => { if (d.item.present && d.item.itemId === id) milk = true })
  bot.client.on('window_items', (d) => { if (d.items.some((i) => i.present && i.itemId === id)) milk = true })
  const e = await summonAt(bot, 'goat', 2.5, 0.5)
  await bot.hold('bucket')
  await bot.cmd('gamemode survival MobBot', 200)
  for (let i = 0; i < 4 && !milk; i++) {
    await bot.stand(e.x - 1.2, bot.state.ground, e.z, -90)
    bot.interact(e)
    await bot.ticks(15)
  }
  await bot.cmd('gamemode creative MobBot', 200)
  await bot.hold('stick')
  return { milk }
}

function loves(species, food) {
  return async (bot) => {
    const seen = watch(bot)
    const e = await summonAt(bot, species, 3.5, 0.5)
    await bot.hold(food)
    await bot.stand(e.x - 1.5, bot.state.ground, e.z, -90)
    bot.interact(e)
    return { loves: !!(await bot.until(() => seen.status.get(e.id)?.has(STATUS_LOVE), 100)) }
  }
}

const SCENARIOS = {
  frog: healthOf('frog'), goat: healthOf('goat'), sniffer: healthOf('sniffer'), warden: healthOf('warden'),
  shulkerShoots, wardenDarkens, wardenBooms, catVariantType, goatMilked,
  goatLoves: loves('goat', 'wheat'), snifferLoves: loves('sniffer', 'torchflower_seeds'), frogLoves: loves('frog', 'slime_ball'),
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
}, 600000)
