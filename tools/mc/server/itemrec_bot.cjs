'use strict'
// Enchanted, named items in entities across a restart: `write` fills a chest cart, a chest boat, an armour stand, a frame and an
// allay and leaves a thrown trident; `read` prints one fact line per holder. usage: itemrec_bot.cjs <host> <port> write|read
const k = require('./vehicle_kit.cjs')

const [host, port, phase] = process.argv.slice(2)
const Y = 150
const CHEST_SLOTS = 27
// First hotbar slot in the window of a single chest.
const CHEST_HOTBAR = 54
// Player inventory: first hotbar slot.
const HOTBAR = 36
const AT = { chest_minecart: 2.5, chest_boat: 6.5, armor_stand: 10.5, item_frame: 14.5, allay: 18.5, trident: 24.5 }

const bot = k.connect(host, port, 'Boater')
const equipment = new Map()
let inventory = []
bot.c.on('entity_equipment', (d) => { for (const q of d.equipments) equipment.set(d.entityId + ':' + q.slot, q.item) })
bot.c.on('window_items', (d) => { if (d.windowId === 0) inventory = d.items })
bot.c.on('set_slot', (d) => { if (d.windowId === 0) inventory[d.slot] = d.item })

let age = 0n
bot.c.on('update_time', (d) => { age = BigInt.asIntN(64, (BigInt(d.age[0]) << 32n) | BigInt(d.age[1] >>> 0)) })
const serverTicks = async (n) => { const end = age + BigInt(n); await k.until(() => age >= end, 60000) }

const command = async (text, wait = 250) => { bot.c.chat(text); await k.sleep(wait) }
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

async function hold (itemName, tag) {
  await command('/gamemode creative Boater')
  bot.c.write('held_item_slot', { slotId: 0 })
  bot.c.write('set_creative_slot', { slot: HOTBAR, item: { present: true, itemId: k.data.itemsByName[itemName].id, itemCount: 1, nbtData: tag } })
  await k.sleep(300)
}

// Waits for the teleport itself: on a loaded server a command answers seconds later, and before the op it does nothing.
const beside = async (x, z = -1.5) => {
  const there = () => Math.abs(bot.pos.x - x) < 0.1 && Math.abs(bot.pos.z - z) < 0.1 && Math.abs(bot.pos.y - Y) < 1.5
  for (let i = 0; i < 6 && !there(); i++) {
    await command(`/tp Boater ${x} ${Y} ${z}`, 100)
    await k.until(there, 10000)
  }
  await k.sleep(500)
  k.look(bot, 0, 30)
}

async function find (type) {
  await beside(AT[type])
  const near = () => k.of(bot, type).find((e) => Math.abs(e.x - AT[type]) < 2)
  await k.until(() => near(), 30000)
  return near()
}

async function openChest (e, boat) {
  bot.window = null
  if (boat) k.sneak(bot, true)
  await k.sleep(200)
  k.interact(bot, e.eid, boat)
  await k.until(() => bot.window && bot.window.items.length, 20000)
  if (boat) k.sneak(bot, false)
}

async function closeChest () {
  if (bot.window) bot.c.write('close_window', { windowId: bot.window.id })
  await k.sleep(300)
}

async function stow (type, item, tag) {
  await command(`/summon ${type} ${AT[type]} ${Y + 0.1} 0.5`, 600)
  const e = await find(type)
  await hold(item, tag)
  await openChest(e, type === 'chest_boat')
  bot.c.write('window_click', { windowId: bot.window.id, stateId: bot.window.state, slot: CHEST_HOTBAR, mouseButton: 0, mode: 1, changedSlots: [], cursorItem: { present: false } })
  await k.until(() => bot.window.items[0] && bot.window.items[0].present, 20000)
  await closeChest()
}

const EQUIPMENT_SLOT = { armor_stand: 4, allay: 0 }
const held = (type, e) => type === 'item_frame' ? e.meta[8] : equipment.get(e.eid + ':' + EQUIPMENT_SLOT[type])
const handed = (type, e) => { const item = held(type, e); return Boolean(item && item.present) }

async function hand (type, summon, item, tag, at) {
  await command(summon, 600)
  const e = await find(type)
  await hold(item, tag)
  bot.c.write('use_entity', at ? { target: e.eid, mouse: 2, x: 0, y: at, z: 0, hand: 0, sneaking: false } : { target: e.eid, mouse: 0, hand: 0, sneaking: false })
  if (at) k.interact(bot, e.eid, false)
  await k.until(() => handed(type, e), 20000)
  if (!handed(type, e)) console.log('not handed over: ' + type)
}

async function throwTrident () {
  await beside(AT.trident)
  await hold('trident', tagFor('Fork', 'unbreaking', 3))
  await command('/gamemode survival Boater')
  k.look(bot, 0, 90)
  await k.sleep(300)
  k.useItem(bot)
  // A trident needs ten server ticks of drawing; a loaded server takes long for them.
  await serverTicks(30)
  bot.c.write('block_dig', { status: 5, location: { x: 0, y: 0, z: 0 }, face: 0, sequence: 0 })
  await k.until(() => k.of(bot, 'trident').length > 0, 20000)
  // Away before the stuck trident can be picked up again.
  await beside(0.5, -2.5)
}

async function write () {
  await command(`/fill -2 ${Y - 1} -4 28 ${Y - 1} 3 minecraft:stone`, 800)
  await command(`/fill ${Math.floor(AT.chest_minecart)} ${Y} 0 ${Math.floor(AT.chest_minecart)} ${Y} 0 minecraft:rail`)
  await command('/kill @e[type=!player]', 800)
  await stow('chest_minecart', 'diamond_sword', tagFor('Cart', 'sharpness', 3))
  await stow('chest_boat', 'diamond_pickaxe', tagFor('Boat', 'efficiency', 4))
  await hand('armor_stand', `/summon armor_stand ${AT.armor_stand} ${Y} 0.5`, 'diamond_chestplate', tagFor('Stand', 'protection', 2), 1.1)
  await command(`/setblock ${Math.floor(AT.item_frame)} ${Y} 1 minecraft:stone`)
  await hand('item_frame', `/summon item_frame ${AT.item_frame} ${Y} 0.5 {Facing:2b}`, 'diamond_axe', tagFor('Frame', 'fortune', 1))
  await hand('allay', `/summon allay ${AT.allay} ${Y} 0.5 {NoAI:1b,PersistenceRequired:1b}`, 'diamond_shovel', tagFor('Allay', 'silk_touch', 1))
  await throwTrident()
}

const say = (name, value) => console.log(name + ' ' + value)

async function read () {
  await command('/gamemode creative Boater')
  for (const type of ['chest_minecart', 'chest_boat']) {
    const e = await find(type)
    if (!e) { say(type, 'gone'); continue }
    await openChest(e, type === 'chest_boat')
    say(type, bot.window ? describe(bot.window.items.slice(0, CHEST_SLOTS).find((i) => i.present)) : 'shut')
    await closeChest()
  }
  const stand = await find('armor_stand')
  await k.sleep(500)
  say('armor_stand', stand ? describe(equipment.get(stand.eid + ':4')) : 'gone')
  const frame = await find('item_frame')
  await k.sleep(500)
  say('item_frame', frame ? describe(frame.meta[8]) : 'gone')
  const allay = await find('allay')
  await k.sleep(500)
  say('allay', allay ? describe(equipment.get(allay.eid + ':0')) : 'gone')
  await command('/gamemode survival Boater')
  await beside(AT.trident)
  await k.until(() => inventory.some((i) => i && i.present && k.data.items[i.itemId].name === 'trident'), 20000)
  say('trident', describe(inventory.find((i) => i && i.present && k.data.items[i.itemId].name === 'trident')))
}

async function main () {
  await k.until(() => bot.pos, 30000)
  // The console ops the bot only after it joined.
  await k.sleep(4000)
  await command('/gamemode creative Boater')
  await beside(AT.chest_minecart)
  await serverTicks(40)
  await (phase === 'write' ? write() : read())
  bot.leaving = true
  process.exit(0)
}

main().catch((err) => { console.log('crash ' + err.stack); process.exit(1) })
