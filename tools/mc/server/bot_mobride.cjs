'use strict'
// Riding: saddles, taming, steering and getting off. `node bot_mobride.cjs host port [scenario]`.
const { run } = require('./mob_kit.cjs')
const { reset } = require('./mob_watch.cjs')

const FLAG_SADDLED = 4
const STATUS_TAMED = 7
const UNMOUNT = 2
const SNEAK_RELEASE = 1
const STEPS = 24
const STRIDE = 0.25
const MOUNT_TRIES = 40

// Who sits on what, the latest synced value per entity and key, and entity events.
function listen(bot) {
  const got = { riders: new Map(), meta: new Map(), status: new Set(), carriedMe: new Set() }
  bot.client.on('set_passengers', (d) => {
    got.riders.set(d.entityId, d.passengers)
    if (d.passengers.includes(bot.state.me)) got.carriedMe.add(d.entityId)
  })
  bot.client.on('entity_metadata', (d) => { for (const m of d.metadata) got.meta.set(`${d.entityId}:${m.key}`, m.value) })
  bot.client.on('entity_status', (d) => got.status.add(`${d.entityId}:${d.entityStatus}`))
  return got
}

// With NBT vanilla skips its spawn rolls (jockeys, babies).
async function summonAdult(bot, species) {
  const known = new Set(bot.of(species).map((e) => e.id))
  await bot.cmd(`summon minecraft:${species} 2.5 ${bot.state.ground} 0.5 {Age:0}`, 300)
  const e = await bot.until(() => bot.of(species).find((x) => !known.has(x.id)), 60)
  if (!e) throw new Error(`no ${species} appeared`)
  await bot.ticks(10)
  return e
}

const mounted = (bot, got, e) => (got.riders.get(e.id) || []).includes(bot.state.me)

async function use(bot, e, item) {
  await bot.hold(item)
  await bot.stand(e.x - 1.5, bot.state.ground, e.z, -90)
  bot.interact(e)
  await bot.ticks(10)
}

async function mount(bot, got, e) {
  await use(bot, e, null)
  return !!(await bot.until(() => mounted(bot, got, e), 20))
}

async function getOff(bot, got, e) {
  bot.client.write('steer_vehicle', { sideways: 0, forward: 0, jump: UNMOUNT })
  const off = await bot.until(() => !mounted(bot, got, e), 40)
  bot.client.write('entity_action', { entityId: bot.state.me, actionId: SNEAK_RELEASE, jumpBoost: 0 })
  await bot.ticks(10)
  return !!off
}

// Drives the mount east as its client would, then gets off and sees where that leaves the player.
async function ride(bot, got, e) {
  const start = e.x
  for (let i = 1; i <= STEPS; i++) {
    bot.client.write('vehicle_move', { x: start + i * STRIDE, y: bot.state.ground, z: e.z, yaw: -90, pitch: 0 })
    await bot.ticks(1)
  }
  const off = await getOff(bot, got, e)
  return { off, carried: bot.state.pos.x > start + STEPS * STRIDE - 3 }
}

// Sits it out until the animal gives in.
async function tame(bot, got, e) {
  for (let i = 0; i < MOUNT_TRIES; i++) {
    if (got.status.has(`${e.id}:${STATUS_TAMED}`)) return true
    if (!mounted(bot, got, e)) await mount(bot, got, e)
    await bot.until(() => !mounted(bot, got, e) || got.status.has(`${e.id}:${STATUS_TAMED}`), 200)
  }
  return false
}

const saddleBit = (got, e) => (got.meta.get(`${e.id}:17`) & FLAG_SADDLED) !== 0

function baited(species, bait, key) {
  return async (bot, got) => {
    const e = await summonAdult(bot, species)
    const bare = await mount(bot, got, e)
    await use(bot, e, 'saddle')
    const saddled = got.meta.get(`${e.id}:${key}`) === true
    const seated = await mount(bot, got, e)
    await bot.hold(bait)
    return { mountsBare: bare, saddled, seated, ...(await ride(bot, got, e)) }
  }
}

function steed(species) {
  return async (bot, got) => {
    const e = await summonAdult(bot, species)
    // an untamed one may have thrown the rider before anyone looks
    await mount(bot, got, e)
    const first = got.carriedMe.has(e.id)
    const tamed = await tame(bot, got, e)
    if (mounted(bot, got, e)) await getOff(bot, got, e)
    await use(bot, e, 'saddle')
    const saddled = saddleBit(got, e)
    const seated = await mount(bot, got, e)
    return { first, tamed, saddled, seated, ...(await ride(bot, got, e)) }
  }
}

async function camel(bot, got) {
  const e = await summonAdult(bot, 'camel')
  await use(bot, e, 'saddle')
  const saddled = saddleBit(got, e)
  const seated = await mount(bot, got, e)
  return { saddled, seated, ...(await ride(bot, got, e)) }
}

async function llama(bot, got) {
  const e = await summonAdult(bot, 'llama')
  await mount(bot, got, e)
  const first = got.carriedMe.has(e.id)
  const tamed = await tame(bot, got, e)
  const off = mounted(bot, got, e) ? await getOff(bot, got, e) : true
  return { first, tamed, off }
}

const SCENARIOS = {
  pig: baited('pig', 'carrot_on_a_stick', 17),
  strider: baited('strider', 'warped_fungus_on_a_stick', 19),
  horse: steed('horse'),
  donkey: steed('donkey'),
  mule: steed('mule'),
  camel,
  llama,
}

run(async (bot, facts) => {
  const only = process.argv[4]
  const got = listen(bot)
  await bot.cmd('difficulty easy')
  await bot.cmd('gamerule doMobSpawning false')
  await bot.cmd('gamerule doDaylightCycle false')
  await bot.cmd('gamerule doWeatherCycle false')
  for (const [name, scenario] of Object.entries(SCENARIOS)) {
    if (only && name !== only) continue
    await reset(bot)
    facts[name] = await scenario(bot, got)
  }
  await reset(bot)
}, 900000)
