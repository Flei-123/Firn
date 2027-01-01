// SPDX-License-Identifier: MPL-2.0
// Potion, dispenser, enchantment and block click bot of tools/mc/server/items_run.sh (through box_run.sh): prints what it saw as JSON.
'use strict'
const path = require('path')
const { api } = require('./box_api.cjs')
const { startBot } = require('./box_wire763.cjs')
const potions = require('./items/potions.cjs')
const dispensing = require('./items/dispense_items.cjs')
const enchants = require('./items/enchants.cjs')
const hands = require('./items/hands.cjs')
const signs = require('./items/signs.cjs')
const books = require('./items/books.cjs')
const boots = require('./items/boots.cjs')
const washing = require('./items/wash.cjs')
const unproven = require('./items/unproven.cjs')

const root = process.env.MCBOT_MODULES || '/root/firn/tools/mcserver/node_modules'
const data = require(path.join(root, 'minecraft-data'))('1.20.1')
const typeName = (id) => (data.entitiesArray.find((e) => e.internalId === id) || data.entities[id] || {}).name

// `vanishing` kills the bot, which respawns elsewhere: it has to stay last.
const cases = { ...potions, ...dispensing, ...hands, ...signs, ...books, ...boots, ...washing, ...unproven, ...enchants }
const only = process.env.BOX_ONLY ? process.env.BOX_ONLY.split(',') : Object.keys(cases)

function listen(bot) {
  return (c) => {
    c.on('spawn_entity', (d) => bot.ref && bot.ref.seen.spawned.set(d.entityId, typeName(d.type)))
    c.on('entity_metadata', (d) => {
      if (!bot.ref) return
      const known = bot.ref.seen.meta.get(d.entityId) || {}
      for (const m of d.metadata) known[m.key] = m.value
      bot.ref.seen.meta.set(d.entityId, known)
    })
    c.on('world_event', (d) => bot.ref && bot.ref.seen.events.push([d.effectId, d.data]))
  }
}

async function main() {
  const holder = {}
  const login = {}
  const bot = await startBot('BoxBot', (c) => {
    c.on('login', (d) => { login.id = d.entityId })
    listen(holder)(c)
  })
  bot.self = login.id
  bot.seen = { spawned: new Map(), meta: new Map(), events: [] }
  holder.ref = bot
  const a = api(bot)
  const out = {}
  for (const name of only) await cases[name](a, bot, out)
  await a.settle()
  out.errors = bot.w.errors
  console.log(JSON.stringify(out, null, 1))
  process.exit(0)
}

main().catch((e) => { console.error(e); process.exit(1) })
