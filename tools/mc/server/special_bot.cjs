'use strict'
// Crafting recipes that read item tags: lays each one out in a crafting table, prints the result, takes it and prints what stays
// in the grid and what arrived. usage: special_bot.cjs <host> <port> run
const kit = require('./record_kit.cjs')

const { k } = kit
const [host, port] = process.argv.slice(2)
const Y = 150
// Crafting table window: result, 3x3 grid, main inventory, hotbar.
const GRID = 1
const CELLS = 9
const MAIN = 10
const WINDOW_END = 46

const { bot, command, beside, settle, leave } = kit.connect(host, port, 'Crafter', Y)

const byte = (value) => ({ type: 'byte', value })
const int = (value) => ({ type: 'int', value })
const short = (value) => ({ type: 'short', value })
const text = (value) => ({ type: 'string', value })
const compound = (value) => ({ type: 'compound', value })
const list = (type, value) => ({ type: 'list', value: { type, value } })
const root = (value) => ({ type: 'compound', name: '', value })

const star = (color) => root({ Explosion: compound({ Type: byte(1), Colors: { type: 'intArray', value: [color] } }) })
const patterned = (pattern) => root({ BlockEntityTag: compound({ Patterns: list('compound', [{ Pattern: text(pattern), Color: int(14) }]) }) })
const named = (name, extra = {}) => ({ Name: text(JSON.stringify({ text: name })), ...extra })
const ench = (entries) => list('compound', entries.map(([id, level]) => ({ id: text('minecraft:' + id), lvl: short(level) })))
const book = root({ title: text('Notes'), author: text('Crafter'), pages: list('string', [JSON.stringify({ text: 'one' })]) })

const ARROWS = { 0: 'arrow', 1: 'arrow', 2: 'arrow', 3: 'arrow', 4: ['lingering_potion', root({ Potion: text('minecraft:poison') })], 5: 'arrow', 6: 'arrow', 7: 'arrow', 8: 'arrow' }
// name -> cell -> item or [item, tag]
const CASES = {
  rocket: ['paper', 'gunpowder', 'gunpowder', ['firework_star', star(255)]],
  rocketPlain: ['paper', 'gunpowder'],
  rocketTooMuch: ['paper', 'gunpowder', 'gunpowder', 'gunpowder', 'gunpowder'],
  star: ['gunpowder', 'red_dye', 'blue_dye', 'diamond', 'glowstone_dust', 'feather'],
  starHead: ['gunpowder', 'white_dye', 'creeper_head'],
  fade: [['firework_star', star(65280)], 'lime_dye', 'black_dye'],
  armor: [['leather_chestplate', root({ display: compound(named('Coat', { color: int(3949738) })) })], 'red_dye', 'white_dye'],
  armorNew: ['leather_boots', 'yellow_dye'],
  armorMix: ['leather_helmet', 'lime_dye', 'magenta_dye', 'brown_dye'],
  shulker: [['shulker_box', root({ display: compound(named('Crate')) })], 'blue_dye'],
  banner: [['white_banner', patterned('bs')], 'white_banner'],
  bannerColors: [['white_banner', patterned('bs')], 'red_banner'],
  shield: ['shield', ['red_banner', patterned('cr')]],
  shieldTaken: [['shield', root({ BlockEntityTag: compound({ Base: int(0) }) })], 'red_banner'],
  stew: ['bowl', 'brown_mushroom', 'red_mushroom', 'allium'],
  stewDaisy: ['oxeye_daisy', 'bowl', 'red_mushroom', 'brown_mushroom'],
  arrows: ARROWS,
  repair: [['wooden_pickaxe', root({ Damage: int(40), Enchantments: ench([['vanishing_curse', 1], ['efficiency', 2]]), display: compound(named('Old')) })],
    ['wooden_pickaxe', root({ Damage: int(45) })]],
  books: [['written_book', book], 'writable_book', 'writable_book'],
  maps: [['filled_map', root({ map: int(0) })], 'map', 'map'],
  pot: { 1: 'angler_pottery_sherd', 3: 'brick', 5: 'prize_pottery_sherd', 7: 'brick' }
}

// Every entry counts here, the damage of a repair included; only the key order of a server does not.
const plain = (node) => {
  if (node === null || typeof node !== 'object') return node
  if (Array.isArray(node)) return node.map(plain)
  if ('type' in node && 'value' in node) return plain(node.value)
  return Object.fromEntries(Object.keys(node).sort().filter((key) => key !== 'RepairCost').map((key) => [key, plain(node[key])]))
}
const describe = (item) => item && item.present ? k.itemName(item) + ':' + JSON.stringify(item.nbtData ? plain(item.nbtData) : {}) : 'empty'

const creativeSlot = (slot, item) => bot.c.write('set_creative_slot', { slot, item })

async function emptyInventory () {
  for (let slot = 9; slot <= 45; slot++) creativeSlot(slot, { present: false })
  await k.sleep(400)
}

async function open () {
  bot.window = null
  bot.c.write('block_place', { hand: 0, location: { x: 0, y: Y, z: 0 }, direction: 2, cursorX: 0.5, cursorY: 0.5, cursorZ: 0, insideBlock: false, sequence: 2 })
  await k.until(() => bot.window && bot.window.items.length, 20000)
}

const click = (slot, mouseButton, mode) => bot.c.write('window_click', { windowId: bot.window.id, stateId: bot.window.state, slot, mouseButton, mode, changedSlots: [], cursorItem: { present: false } })

async function layOut (cells) {
  let hot = 0
  for (const [cell, spec] of Object.entries(cells)) {
    const [name, tag] = Array.isArray(spec) ? spec : [spec]
    creativeSlot(36 + hot, { present: true, itemId: k.data.itemsByName[name].id, itemCount: 1, nbtData: tag })
    await k.sleep(80)
    click(GRID + Number(cell), hot, 2)
    await k.sleep(80)
    hot = (hot + 1) % 9
  }
}

async function run (name, cells) {
  await emptyInventory()
  await open()
  if (!bot.window) return console.log(name + ' shut')
  await layOut(cells)
  await k.sleep(700)
  console.log(`${name} result=${describe(bot.window.items[0])}`)
  if (bot.window.items[0] && bot.window.items[0].present) {
    click(0, 0, 1)
    await k.sleep(700)
    const stay = bot.window.items.slice(GRID, GRID + CELLS).map((item, cell) => item.present ? cell + '=' + describe(item) : '').filter(Boolean)
    console.log(`${name} stays=${stay.join(' ')}`)
    const got = bot.window.items.slice(MAIN, WINDOW_END).filter((item) => item.present).map(describe).sort()
    console.log(`${name} got=${got.join(' ')}`)
  }
  bot.c.write('close_window', { windowId: bot.window.id })
  await k.sleep(300)
}

kit.run(async () => {
  await settle(0.5)
  await command(`/fill -2 ${Y - 1} -4 3 ${Y - 1} 3 minecraft:stone`, 800)
  await command(`/setblock 0 ${Y} 0 minecraft:crafting_table`, 600)
  await beside(0.5)
  for (const [name, cells] of Object.entries(CASES)) await run(name, cells)
  leave()
})
