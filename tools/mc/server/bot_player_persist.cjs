// SPDX-License-Identifier: MPL-2.0
// bot_player_persist.cjs <host> <port> write|read: sets experience, game rules and items, or reports what a join shows of them.
'use strict'
const { api } = require('./box_api.cjs')
const { startBot } = require('./box_wire763.cjs')

const tool = { damage: 7, enchantments: [['efficiency', 3], ['unbreaking', 2]] }
const RULES = { keepInventory: 'true', randomTickSpeed: '7', doFireTick: 'false' }

// Only the value: vanilla sends a translation key, the Firn server the finished English sentence.
const queried = (chat) => (chat.match(/(true|false|\d+)"?\]?\}?\s*$/) || [null, chat])[1]

async function write(a) {
  await a.command('experience add @s 7 levels')
  await a.command('experience add @s 5 points')
  for (const [rule, value] of Object.entries(RULES)) await a.command(`gamerule ${rule} ${value}`)
  await a.give(9, 'diamond_pickaxe', 1, tool)
  await a.give(12, 'cobblestone', 12)
  await a.give(5, 'iron_helmet', 1)
  await a.give(40, 'bread', 3)
  await a.move(3)
  await a.sync()
}

async function main() {
  const phase = process.argv[4]
  const seen = { experience: null, chat: [] }
  const bot = await startBot('KeepBot', (c) => {
    c.on('experience', (p) => { seen.experience = [p.level, p.totalExperience, p.experienceBar.toFixed(4)] })
    c.on('system_chat', (p) => seen.chat.push(p.content))
  })
  const a = api(bot)
  const out = {}
  if (phase === 'write') await write(a)
  else {
    await a.sync()
    out.position = [bot.pos.x, bot.pos.z]
    out.experience = seen.experience
    out.slots = a.contents().slots
    for (const rule of Object.keys(RULES)) {
      seen.chat.length = 0
      await a.command(`gamerule ${rule}`)
      out[rule] = queried(seen.chat.join(' '))
    }
  }
  out.errors = bot.w.errors
  console.log(JSON.stringify(out))
  process.exit(0)
}

main().catch((e) => { console.error(e); process.exit(1) })
