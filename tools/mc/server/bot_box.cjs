// SPDX-License-Identifier: MPL-2.0
// Container bot of tools/mc/server/box_run.sh: prints what it saw as JSON.
'use strict'
const { api } = require('./box_api.cjs')
const { startBot } = require(`./box_wire${process.env.BOX_PROTOCOL || '763'}.cjs`)
const s = require('./box_scenarios.cjs')
const { drops } = require('./box_drops.cjs')
const { machines } = require('./box_machines.cjs')

const only = process.env.BOX_ONLY ? process.env.BOX_ONLY.split(',') : null

async function main() {
  const bot = await startBot('BoxBot')
  const a = api(bot)
  const out = {}
  const run = async (name, f) => { if (!only || only.includes(name)) await f() }
  await s.prepare(a)
  await run('crafting', () => s.crafting(a, out))
  await run('chest', () => s.chest(a, out))
  await run('breaking', () => s.breaking(a, bot, out))
  await run('others', () => s.others(a, out))
  await run('furnace', () => s.furnace(a, bot, out))
  await run('comparator', () => s.comparator(a, out))
  await run('machines', () => machines(a, out))
  // Vanilla 26.3 does not accept the bot's survival digging, so 777 has no oracle for drops.
  if ((process.env.BOX_PROTOCOL || '763') === '763') await run('drops', () => drops(a, bot, out))
  await a.settle()
  out.errors = bot.w.errors
  console.log(JSON.stringify(out, null, 1))
  process.exit(0)
}

main().catch((e) => { console.error(e); process.exit(1) })
