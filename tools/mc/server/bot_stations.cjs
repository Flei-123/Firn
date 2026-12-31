// SPDX-License-Identifier: MPL-2.0
// Work window bot of tools/mc/server/stations_run.sh (through box_run.sh): prints what it saw as JSON.
'use strict'
const { api } = require('./box_api.cjs')
const { startBot } = require('./box_wire763.cjs')
const { stonecutter, grindstone, smithing } = require('./stations/crafting_stations.cjs')
const { anvil } = require('./stations/anvil.cjs')
const { enchanting } = require('./stations/enchanting.cjs')
const { brewing } = require('./stations/brewing.cjs')

const { bookshelves, anvilWear, grindstoneXp, brewingSides, instantPotions } = require('./stations/verify.cjs')

const { loom } = require('./stations/loom.cjs')

const { beacon } = require('./stations/beacon.cjs')

const cases = { stonecutter, grindstone, smithing, anvil, enchanting, brewing, loom, beacon, bookshelves, anvilWear, grindstoneXp, brewingSides, instantPotions }
const only = process.env.BOX_ONLY ? process.env.BOX_ONLY.split(',') : Object.keys(cases)

async function main() {
  const bot = await startBot('BoxBot')
  const a = api(bot)
  const out = {}
  for (const name of only) await cases[name](a, bot, out)
  await a.settle()
  out.errors = bot.w.errors
  console.log(JSON.stringify(out, null, 1))
  process.exit(0)
}

main().catch((e) => { console.error(e); process.exit(1) })
