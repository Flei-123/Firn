// SPDX-License-Identifier: MPL-2.0
// Throwing, loyalty, impaling, channeling, riptide and the drowned that throws.
'use strict'
const { Y, EAST, WEAPON } = require('../ranged_kit.cjs')

const DROWNED_TRIES = 120

async function ready(t, x, z, enchants, pitch = 0) {
  await t.look(x, z, EAST, pitch)
  await t.give(WEAPON, 'trident', 1, enchants)
  await t.bot.cmd('gamemode survival', 400)
}

async function throwIt(t, held = 15) {
  const mark = t.seen.shots.length
  t.use()
  await t.bot.ticks(held)
  t.release()
  await t.bot.ticks(5)
  return t.seen.fired(mark, 'trident').length
}

// Health the victim loses from one throw; it appears only when the arm is drawn.
async function hit(t, species, z, enchants) {
  await ready(t, 0, z, enchants, 8)
  await t.bot.cmd('gamemode creative', 200)
  const mark = t.bot.mark()
  t.use()
  await t.bot.ticks(15)
  const victim = await t.bot.summon(species, 4, Y, z)
  t.release()
  await t.bot.ticks(15)
  const health = t.bot.since(mark, 'health', victim.id).map((e) => e.value)
  return health.length ? 10 - Math.min(...health) : 0
}

async function thrown(t) {
  await ready(t, 0, 100, [], 25)
  const early = await throwIt(t, 4)
  const full = await throwIt(t)
  const inHand = t.seen.count(WEAPON)
  await t.bot.ticks(20)
  // Walk to where it stuck: about 3 blocks ahead at this angle.
  for (let x = 1; x <= 12 && !t.seen.count(WEAPON); x++) await t.look(x, 100, EAST, 25)
  return { early, full, inHand, backInHand: t.seen.count(WEAPON), wear: t.seen.wear(WEAPON), damage: await hit(t, 'pig', 120, []) }
}

async function loyalty(t) {
  await ready(t, 0, 140, [['loyalty', 3]], 10)
  const full = await throwIt(t)
  const inHand = t.seen.count(WEAPON)
  await t.bot.ticks(120)
  return { full, inHand, backInHand: t.seen.count(WEAPON) }
}

async function impaling(t) {
  return { without: await hit(t, 'squid', 160, []), with: await hit(t, 'squid', 180, [['impaling', 1]]) }
}

async function channeling(t) {
  await t.bot.cmd('weather thunder 100000', 300)
  // The sky darkens over 100 ticks.
  await t.bot.ticks(120)
  const mark = t.seen.shots.length
  await hit(t, 'pig', 200, [['channeling', 1]])
  // Near the pig only: a thunderstorm also strikes elsewhere on its own.
  const bolts = t.seen.fired(mark, 'lightning_bolt').filter((s) => Math.hypot(s.x - 4, s.z - 200) < 2).length
  await t.bot.cmd('weather clear 100000', 300)
  await t.bot.ticks(120)
  return { bolts }
}

async function riptide(t) {
  await ready(t, 0, 220, [['riptide', 2]])
  let spins = t.seen.spins()
  const dry = { thrown: await throwIt(t), spins: t.seen.spins() - spins, wear: t.seen.wear(WEAPON) }
  await t.bot.cmd(`fill -1 ${Y} 219 1 ${Y + 1} 221 minecraft:water`, 400)
  await t.look(0, 220, EAST, -30)
  spins = t.seen.spins()
  const wet = { thrown: await throwIt(t), spins: t.seen.spins() - spins, wear: t.seen.wear(WEAPON), inHand: t.seen.count(WEAPON) }
  await t.bot.cmd(`fill -1 ${Y} 219 1 ${Y + 1} 221 minecraft:air`, 400)
  return { dry, wet }
}

// A trident left behind is put away with its chunk and comes back with its enchantments.
async function stored(t) {
  await ready(t, 0, 260, [['impaling', 2]], 25)
  const full = await throwIt(t)
  await t.bot.ticks(20)
  await t.bot.cmd(`tp MobBot 2000 ${Y} 260`, 400)
  await t.bot.ticks(200)
  await t.look(-6, 260, EAST, 25)
  await t.bot.ticks(100)
  for (let x = 0; x <= 12 && !t.seen.count(WEAPON); x++) await t.look(x, 260, EAST, 25)
  return { full, backInHand: t.seen.count(WEAPON), impaling: t.seen.enchant(WEAPON, 'impaling') }
}

// One in sixteen drowned holds a trident: summon until one does.
async function armedDrowned(t, z) {
  const held = new Set()
  const trident = t.bot.data.itemsByName.trident.id
  const onEquipment = (d) => { if (d.equipments.some((e) => e.slot === 0 && e.item.itemId === trident)) held.add(d.entityId) }
  t.bot.client.on('entity_equipment', onEquipment)
  let found = null
  for (let i = 0; i < DROWNED_TRIES && !found; i++) {
    const drowned = await t.bot.summon('drowned', 8, Y, z)
    await t.bot.ticks(2)
    if (held.has(drowned.id)) found = drowned
    else await t.bot.cmd('kill @e[type=drowned]', 100)
  }
  t.bot.client.removeListener('entity_equipment', onEquipment)
  return found
}

async function drowned(t) {
  await t.look(0, 240, EAST, 0)
  await t.bot.cmd('time set midnight', 300)
  const found = await armedDrowned(t, 240)
  if (!found) return { armed: false }
  const mark = t.seen.shots.length
  await t.bot.cmd('gamemode survival', 300)
  await t.bot.cmd('effect give MobBot minecraft:resistance 60 4', 200)
  await t.bot.ticks(160)
  const ticks = t.seen.fired(mark, 'trident').map((s) => s.tick)
  await t.bot.cmd('gamemode creative', 300)
  await t.bot.cmd('time set noon', 300)
  return { armed: true, throws: ticks.length, gaps: ticks.slice(1).map((v, i) => v - ticks[i]) }
}

module.exports = { thrown, loyalty, impaling, channeling, riptide, stored, drowned }
