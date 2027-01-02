// SPDX-License-Identifier: MPL-2.0
// Loading, quick charge, multishot and piercing.
'use strict'
const { Y, EAST, WEAPON, ARROWS } = require('../ranged_kit.cjs')

async function ready(t, x, z, enchants, pitch = 0) {
  await t.look(x, z, EAST, pitch)
  await t.give(WEAPON, 'crossbow', 1, enchants)
  await t.give(ARROWS, 'arrow', 64)
  await t.bot.cmd('gamemode survival', 400)
}

async function draw(t, ticks) {
  t.use()
  await t.bot.ticks(ticks)
  t.release()
  await t.bot.ticks(5)
  return { charged: t.seen.charged(), loaded: t.seen.loaded(), arrowsUsed: 64 - t.seen.count(ARROWS) }
}

async function shoot(t) {
  const mark = t.seen.shots.length
  t.use()
  await t.bot.ticks(10)
  return t.seen.fired(mark, 'arrow')
}

// Angle of each arrow against the middle one, in degrees, sorted.
function spread(arrows) {
  const yaw = (a) => Math.atan2(a.vz, a.vx) * 180 / Math.PI
  return arrows.map((a) => Math.round(yaw(a))).sort((a, b) => a - b)
}

async function plain(t) {
  await ready(t, 0, 0, [], -20)
  const early = await draw(t, 15)
  const full = await draw(t, 30)
  const arrows = await shoot(t)
  return { early, full, arrows: arrows.length, after: { charged: t.seen.charged(), wear: t.seen.wear(WEAPON) } }
}

async function quick(t) {
  await ready(t, 0, 20, [['quick_charge', 3]], -20)
  const early = await draw(t, 5)
  const full = await draw(t, 16)
  return { early, full }
}

async function multishot(t) {
  await ready(t, 0, 40, [['multishot', 1]], -20)
  const full = await draw(t, 30)
  const arrows = await shoot(t)
  return { full, arrows: arrows.length, spread: spread(arrows), wear: t.seen.wear(WEAPON) }
}

// Two pigs behind each other; they appear just before the shot so that neither wanders off.
async function twoPigs(t, z, enchants) {
  await ready(t, 0, z, enchants, 8)
  await draw(t, 30)
  await t.bot.cmd('gamemode creative', 200)
  const mark = t.bot.mark()
  const near = await t.bot.summon('pig', 4, Y, z)
  const far = await t.bot.summon('pig', 6, Y, z)
  await shoot(t)
  await t.bot.ticks(20)
  return [near, far].map((pig) => t.bot.since(mark, 'health', pig.id).some((e) => e.value < 10))
}

const piercing = async (t) => ({ without: await twoPigs(t, 60, []), with: await twoPigs(t, 80, [['piercing', 2]]) })

module.exports = { plain, quick, multishot, piercing }
