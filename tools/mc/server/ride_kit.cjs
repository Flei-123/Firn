'use strict'
// Shared half of the riding scenarios: who sits where, getting on and off, steering and taming.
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

module.exports = { listen, summonAdult, mounted, use, mount, getOff, ride, tame }
