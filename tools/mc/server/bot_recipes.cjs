// SPDX-License-Identifier: MPL-2.0
// Recipe bot of tools/mc/server/recipes_run.sh (through box_run.sh): the recipe list, what unlocks, and what a click on a
// recipe puts into the grid, printed as JSON.
'use strict'
const { api } = require('./box_api.cjs')
const { startBot } = require('./box_wire763.cjs')
const { watchBook } = require('./recipes/book_watch.cjs')
const list = require('./recipes/list.cjs')
const unlock = require('./recipes/unlock.cjs')
const place = require('./recipes/place.cjs')

const cases = { ...list, ...unlock, ...place }
const only = process.env.BOX_ONLY ? process.env.BOX_ONLY.split(',') : Object.keys(cases)

async function main() {
  let book
  const bot = await startBot('BoxBot', (c) => { book = watchBook(c) })
  bot.book = book
  const a = api(bot)
  const out = {}
  for (const name of only) await cases[name](a, bot, out)
  await a.settle()
  out.errors = bot.w.errors
  console.log(JSON.stringify(out, null, 1))
  process.exit(0)
}

main().catch((e) => { console.error(e); process.exit(1) })
