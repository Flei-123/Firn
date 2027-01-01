// SPDX-License-Identifier: MPL-2.0
// Books: writing, signing, reading, cloning, and the lectern with its page pulse and comparator.
'use strict'
const { HELD } = require('./dispenser.cjs')

const Z = -2
const UP = 1
const COMPARATOR_TICKS = 10

const nameIn = (a, slot) => {
  const hit = a.contents().slots.split(' {').join('{').split(' ').find((s) => s.startsWith(`${slot}:`))
  return hit ? hit.slice(hit.indexOf(':') + 1) : ''
}

async function write(a, bot, pages, title) {
  bot.c.write('edit_book', { hand: 0, pages, title })
  await a.ticks(5)
  await a.sync()
}

async function writing(a, bot, out) {
  const opened = []
  bot.c.on('open_book', (d) => opened.push(d.hand))
  await a.command('gamemode creative')
  for (let slot = 9; slot <= 44; slot++) await a.give(slot, null)
  await a.give(HELD, 'writable_book', 1)
  await a.hold(HELD)
  await write(a, bot, ['first page', 'second "page"', 'third'], undefined)
  const draft = a.contents().slots
  await write(a, bot, ['one', 'two', 'three'], 'My Book')
  const signed = a.contents().slots
  await write(a, bot, ['changed'], undefined)
  const kept = a.contents().slots
  bot.c.write('use_item', { hand: 0, sequence: ++bot.seq })
  await a.ticks(5)
  out.writing = { draft, signed, kept, opened }
}

async function state(a) {
  await a.ticks(COMPARATOR_TICKS)
  return { lectern: a.block(0, 0, Z), comparator: a.block(0, 0, Z + 1), wire: a.block(0, 0, Z + 2) }
}

async function button(a, bot, id) {
  bot.c.write('enchant_item', { windowId: bot.w.id, enchantment: id })
  await a.ticks(2)
}

async function lectern(a, bot, out) {
  // drops are counted from here on: earlier cases leave items of their own behind
  bot.seen = { spawned: new Map(), meta: new Map(), events: [] }
  await a.command('gamemode creative')
  await a.command(`setblock ~ ~ ~${Z} lectern[facing=south]`)
  await a.command(`setblock ~ ~ ~${Z + 1} comparator[facing=north]`)
  await a.command(`setblock ~ ~ ~${Z + 2} redstone_wire`)
  // the signed book of the writing case is still in the hand
  await a.command('gamemode survival')
  const record = []
  await a.use(0, 0, Z)
  await a.sync()
  record.push({ put: await state(a), hand: nameIn(a, HELD) })
  await a.use(0, 0, Z)
  await a.ticks(5)
  record.push({ window: a.window(), slots: a.contents().slots, page: bot.w.props[0] })
  for (const id of [2, 2, 2, 1, 100]) {
    await button(a, bot, id)
    record.push({ id, page: bot.w.props[0], after: await state(a) })
  }
  await button(a, bot, 3)
  record.push({ taken: await state(a) })
  await a.close()
  record.push({ inventory: a.contents().slots })
  await a.command('gamemode creative')
  await a.use(0, 0, Z)
  await a.sync()
  await a.command(`setblock ~ ~ ~${Z} air`)
  await a.ticks(5)
  record.push({ dropped: [...bot.seen.spawned.values()].filter((t) => t === 'item').length })
  for (const d of [1, 2]) await a.command(`setblock ~ ~ ~${Z + d} air`)
  out.lectern = record
}

// A crafting table window: 0 result, 1..9 grid, 37..45 hotbar. The signed book is copied onto two blank ones.
async function cloning(a, bot, out) {
  await a.command('gamemode creative')
  for (let slot = 9; slot <= 44; slot++) await a.give(slot, null)
  await a.give(HELD, 'writable_book', 1)
  await a.hold(HELD)
  await write(a, bot, ['copied'], 'Original')
  await a.give(9, 'writable_book', 1)
  await a.give(10, 'writable_book', 1)
  await a.command(`setblock ~ ~ ~${Z} crafting_table`)
  await a.give(37, null)
  await a.command('gamemode survival')
  await a.use(0, 0, Z)
  await a.sync()
  // window slot 10 is inventory slot 9
  for (const [from, to] of [[37, 1], [10, 2], [11, 3]]) {
    await a.left(from)
    await a.left(to)
  }
  await a.sync()
  const offered = a.contents()
  await a.shift(0)
  await a.sync()
  out.cloning = { offered, after: a.contents() }
  await a.close()
  await a.command(`setblock ~ ~ ~${Z} air`)
}

module.exports = { writing, lectern, cloning }
