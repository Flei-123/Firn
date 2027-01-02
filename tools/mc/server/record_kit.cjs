'use strict'
// What the restart bots share (restart_pair.sh): one client, waiting for server state, creative items and comparable item text.
const k = require('./vehicle_kit.cjs')

// First hotbar slot of the player inventory window.
const HOTBAR = 36

const short = (value) => ({ type: 'short', value })
const text = (value) => ({ type: 'string', value })
const compound = (value) => ({ type: 'compound', value })
const tagFor = (name, enchantment, level) => ({
  type: 'compound',
  name: '',
  value: {
    Enchantments: { type: 'list', value: { type: 'compound', value: [{ id: text('minecraft:' + enchantment), lvl: short(level) }] } },
    display: compound({ Name: text(JSON.stringify({ text: name })) })
  }
})

// Sorted and reduced to what the item carries, so that the key order of a server does not matter.
const plain = (node) => {
  if (node === null || typeof node !== 'object') return node
  if (Array.isArray(node)) return node.map(plain)
  if ('type' in node && 'value' in node) return plain(node.value)
  return Object.fromEntries(Object.keys(node).sort().filter((key) => key !== 'RepairCost' && key !== 'Damage').map((key) => [key, plain(node[key])]))
}
const describe = (item) => item && item.present ? k.itemName(item) + ':' + JSON.stringify(item.nbtData ? plain(item.nbtData) : {}) : 'empty'

function connect (host, port, name, y) {
  const bot = k.connect(host, port, name)
  bot.inventory = []
  bot.c.on('window_items', (d) => { if (d.windowId === 0) bot.inventory = d.items })
  bot.c.on('set_slot', (d) => { if (d.windowId === 0) bot.inventory[d.slot] = d.item })
  let age = 0n
  bot.c.on('update_time', (d) => { age = BigInt.asIntN(64, (BigInt(d.age[0]) << 32n) | BigInt(d.age[1] >>> 0)) })

  const serverTicks = async (n) => { const end = age + BigInt(n); await k.until(() => age >= end, 120000) }
  const command = async (line, wait = 250) => { bot.c.chat(line); await k.sleep(wait) }

  async function hold (itemName, tag, count = 1) {
    await command('/gamemode creative ' + name)
    bot.c.write('held_item_slot', { slotId: 0 })
    bot.c.write('set_creative_slot', { slot: HOTBAR, item: { present: true, itemId: k.data.itemsByName[itemName].id, itemCount: count, nbtData: tag } })
    await k.sleep(300)
  }

  // Waits for the teleport itself: on a loaded server a command answers seconds later, and before the op it does nothing.
  async function beside (x, z = -1.5) {
    const there = () => Math.abs(bot.pos.x - x) < 0.1 && Math.abs(bot.pos.z - z) < 0.1 && Math.abs(bot.pos.y - y) < 1.5
    for (let i = 0; i < 6 && !there(); i++) {
      await command(`/tp ${name} ${x} ${y} ${z}`, 100)
      await k.until(there, 10000)
    }
    await k.sleep(500)
    k.look(bot, 0, 30)
  }

  // Joined, op from the console, creative and on the platform.
  async function settle (x) {
    await k.until(() => bot.pos, 30000)
    await k.sleep(4000)
    await command('/gamemode creative ' + name)
    await beside(x)
    await serverTicks(40)
  }

  function leave () {
    bot.leaving = true
    process.exit(0)
  }

  return { bot, serverTicks, command, hold, beside, settle, leave }
}

const run = (main) => main().catch((err) => { console.log('crash ' + err.stack); process.exit(1) })

module.exports = { k, HOTBAR, tagFor, describe, connect, run }
