// SPDX-License-Identifier: MPL-2.0
// Washing at a water cauldron: a dyed leather tunic, a banner with two patterns, a coloured shulker box.
'use strict'
const path = require('path')
const { HELD } = require('./dispenser.cjs')
const data = require(path.join(process.env.MCBOT_MODULES || '/root/firn/tools/mcserver/node_modules', 'minecraft-data'))('1.20.1')

const Z = -2

const int = (value) => ({ type: 'int', value })
const compound = (value) => ({ type: 'compound', value })
const pattern = (code, colour) => ({ Pattern: { type: 'string', value: code }, Color: int(colour) })

const items = [
  ['leather_chestplate', { display: compound({ color: int(0xb02e26) }) }],
  ['white_banner', { BlockEntityTag: compound({ Patterns: { type: 'list', value: { type: 'compound', value: [pattern('bs', 14), pattern('ts', 4)] } } }) }],
  ['red_shulker_box', undefined],
]

async function wash(a, bot, out) {
  const record = []
  for (const [name, nbt] of items) {
    await a.command('gamemode creative')
    for (let slot = 9; slot <= 44; slot++) await a.give(slot, null)
    await a.command(`setblock ~ ~ ~${Z} water_cauldron[level=3]`)
    bot.c.write('set_creative_slot', { slot: HELD, item: { present: true, itemId: data.itemsByName[name].id, itemCount: 1, nbtData: nbt && { type: 'compound', name: '', value: nbt } } })
    await a.hold(HELD)
    await a.command('gamemode survival')
    await a.use(0, 0, Z)
    await a.ticks(5)
    await a.sync()
    record.push({ name, cauldron: a.block(0, 0, Z), slots: a.contents().slots })
  }
  await a.command(`setblock ~ ~ ~${Z} air`)
  out.wash = record
}

module.exports = { wash }
