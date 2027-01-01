// SPDX-License-Identifier: MPL-2.0
// Signs and hanging signs: editor, dye, glow ink, wax, both sides and what a newcomer reads from the chunk.
'use strict'
const { plainNbt, startBot } = require('../box_wire763.cjs')
const { HELD } = require('./dispenser.cjs')

const Z = -2
const UP = 1
const DOWN = 0
const SOUTH = 3
const HANG_X = 2
const ROOF_Y = 3
const WALL_X = -2
const WAXED_EVENT = 3003

const offset = (bot, p) => `${p.x - bot.base.x},${p.y - bot.base.y},${p.z - bot.base.z}`

function watch(bot) {
  const seen = { editors: [], data: new Map() }
  bot.c.on('open_sign_entity', (d) => seen.editors.push(`${offset(bot, d.location)} ${d.isFrontText}`))
  bot.c.on('tile_entity_data', (d) => seen.data.set(offset(bot, d.location), plainNbt(d.nbtData)))
  return seen
}

const editor = (seen) => seen.editors.splice(0).join(';')
const data = (seen, x, y, z) => seen.data.get(`${x},${y},${z}`) || ''

async function write(a, bot, x, y, z, front, lines) {
  const location = { x: bot.base.x + x, y: bot.base.y + y, z: bot.base.z + z }
  bot.c.write('update_sign', { location, isFrontText: front, text1: lines[0], text2: lines[1], text3: lines[2], text4: lines[3] })
  await a.ticks(5)
}

async function hold(a, item, count) {
  await a.command('gamemode creative')
  await a.give(HELD, item, count)
  await a.hold(HELD)
  await a.command('gamemode survival')
}

async function reset(a) {
  await a.command('gamemode creative')
  for (let slot = 9; slot <= 44; slot++) await a.give(slot, null)
  await a.command(`setblock ~ ~ ~${Z} air`)
  await a.command(`setblock ~${HANG_X} ~${ROOF_Y} ~ air`)
  await a.command(`setblock ~${WALL_X} ~ ~${Z} air`)
  await a.command(`setblock ~${WALL_X} ~ ~${Z - 1} air`)
}

async function click(a, x, y, z, face) {
  await a.use(x, y, z, face)
  await a.ticks(5)
}

// Every applicator once on the front: what the sign shows and what is left in the hand.
async function decorate(a, seen, record) {
  for (const item of ['red_dye', 'red_dye', 'glow_ink_sac', 'ink_sac', 'honeycomb', 'blue_dye']) {
    await hold(a, item, 2)
    await click(a, 0, 0, Z)
    await a.sync()
    record.push({ item, sign: data(seen, 0, 0, Z), editor: editor(seen), hand: a.contents().slots })
  }
}

// A second player sees the sign through the chunk it is sent with.
async function newcomer(bot) {
  const found = []
  const listen = (c) => c.on('map_chunk', (d) => {
    for (const e of d.blockEntities) if (e.type === 7 && e.nbtData) found.push(plainNbt(e.nbtData))
  })
  const other = await startBot('SignReader', listen)
  other.c.end()
  return found.sort()
}

async function signs(a, bot, out) {
  const seen = watch(bot)
  const record = []
  await reset(a)
  await hold(a, 'oak_sign', 4)
  await click(a, 0, -1, Z, UP)
  record.push({ placed: a.block(0, 0, Z), editor: editor(seen), sign: data(seen, 0, 0, Z) })
  await write(a, bot, 0, 0, Z, true, ['Hello', 'w\u00a7cor"ld\\', '', 'end'])
  record.push({ written: data(seen, 0, 0, Z) })
  await write(a, bot, 0, 0, Z, true, ['again', '', '', ''])
  record.push({ refused: data(seen, 0, 0, Z) })
  await hold(a, null)
  await click(a, 0, 0, Z)
  record.push({ reopened: editor(seen) })
  await write(a, bot, 0, 0, Z, true, ['second', '', '', ''])
  // from behind the same click writes the back
  await a.command(`tp @s ~ ~ ~${2 * Z}`)
  await click(a, 0, 0, Z)
  record.push({ behind: editor(seen) })
  await write(a, bot, 0, 0, Z, false, ['back', 'side', '', ''])
  record.push({ both: data(seen, 0, 0, Z) })
  await a.command(`tp @s ~ ~ ~${-2 * Z}`)
  await decorate(a, seen, record)
  record.push({ events: bot.seen.events.filter((e) => e[0] === WAXED_EVENT).length })
  out.signs = record
  out.signNewcomer = await newcomer(bot)
}

async function hanging(a, bot, out) {
  const seen = watch(bot)
  await reset(a)
  await a.command(`setblock ~${HANG_X} ~${ROOF_Y} ~ stone`)
  await hold(a, 'oak_hanging_sign', 4)
  await click(a, HANG_X, ROOF_Y, 0, DOWN)
  const ceiling = { placed: a.block(HANG_X, ROOF_Y - 1, 0), editor: editor(seen) }
  await write(a, bot, HANG_X, ROOF_Y - 1, 0, true, ['hang', '', '', ''])
  ceiling.sign = data(seen, HANG_X, ROOF_Y - 1, 0)
  await click(a, HANG_X, ROOF_Y - 1, 0, DOWN)
  ceiling.chained = a.block(HANG_X, ROOF_Y - 2, 0)
  ceiling.chainEditor = editor(seen)
  out.hanging = ceiling
  await a.command(`setblock ~${WALL_X} ~ ~${Z - 1} stone`)
  await hold(a, 'oak_sign', 4)
  await click(a, WALL_X, 0, Z - 1, SOUTH)
  const wall = { placed: a.block(WALL_X, 0, Z), editor: editor(seen) }
  await write(a, bot, WALL_X, 0, Z, true, ['wall', '', '', ''])
  wall.sign = data(seen, WALL_X, 0, Z)
  out.wallSign = wall
}

module.exports = { signs, hanging }
