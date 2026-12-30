// SPDX-License-Identifier: MPL-2.0
// bot_box_persist.cjs <host> <port> write|read: fills the inventory and a chest, or reports what is in them, for box_persist_run.sh.
'use strict'
const { api } = require('./box_api.cjs')
const { startBot } = require('./box_wire763.cjs')

// Above the player's head: free in any terrain. A click on air puts the block right there, as in vanilla.
const CHEST = [2, 3, 0]
const tool = { damage: 7, enchantments: [['efficiency', 3], ['unbreaking', 2]] }

// Chest window: 0..26 chest, 27..53 main, 54..62 hotbar.
async function fill(a) {
  await a.give(9, 'diamond_pickaxe', 1, tool)
  await a.give(10, 'oak_planks', 33)
  await a.give(11, 'iron_axe', 1, tool)
  await a.give(12, 'cobblestone', 12)
  await a.give(36, 'chest', 1)
  await a.hold(36)
  // Top face of an air block: the chest lands in the clicked cell itself; the second click opens it.
  await a.use(...CHEST)
  await a.use(...CHEST)
  await a.sync()
  await a.shift(27)
  await a.shift(28)
  await a.sync()
}

async function main() {
  const phase = process.argv[4]
  const bot = await startBot('KeepBot')
  const a = api(bot)
  if (phase === 'write') await fill(a)
  else {
    await a.use(...CHEST)
    await a.sync()
  }
  const out = { window: a.window(), block: a.block(...CHEST), ...a.contents(), errors: bot.w.errors }
  console.log(JSON.stringify(out))
  process.exit(0)
}

main().catch((e) => { console.error(e); process.exit(1) })
