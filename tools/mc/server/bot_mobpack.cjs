'use strict'
// Mount inventories: saddle, armor, carpet, chest, the inventory key and what drops. `node bot_mobpack.cjs host port [scenario]`.
const { run } = require('./mob_kit.cjs')
const { reset } = require('./mob_watch.cjs')
const ride = require('./ride_kit.cjs')
const windows = require('./window_kit.cjs')

const FLAG_SADDLED = 4
const KEY_FLAGS = 17
const KEY_CHEST = 18
const KEY_SWAG = 20
const EQUIP_CHEST = 4
const DROP_WAIT = 40

function listenEquipment(bot, got) {
  got.armor = new Map()
  bot.client.on('entity_equipment', (d) => {
    for (const q of d.equipments) if ((q.slot & 0x7f) === EQUIP_CHEST) got.armor.set(d.entityId, q.item.present ? bot.data.items[q.item.itemId].name : '-')
  })
}

const saddleBit = (got, e) => (got.meta.get(`${e.id}:${KEY_FLAGS}`) & FLAG_SADDLED) !== 0

async function tamed(bot, got, species) {
  const e = await ride.summonAdult(bot, species)
  if (!(await ride.tame(bot, got, e))) throw new Error(`${species} not tamed`)
  if (ride.mounted(bot, got, e)) await ride.getOff(bot, got, e)
  return e
}

// What lies around after its death, without the loot table's leather.
async function dropped(bot, species) {
  const before = new Set(bot.of('item').map((i) => i.id))
  await bot.cmd(`kill @e[type=minecraft:${species}]`, 500)
  await bot.ticks(DROP_WAIT)
  return bot.of('item').filter((i) => !before.has(i.id) && i.item && i.item.name !== 'leather').map((i) => i.item.name).sort().join(',')
}

async function horse(bot, got, win) {
  const out = {}
  const e = await tamed(bot, got, 'horse')
  await ride.mount(bot, got, e)
  out.bareCarried = (await ride.ride(bot, got, e)).carried
  out.opens = await windows.openByClick(bot, win, e)
  out.slots = win.open && win.open.slots
  const at = await windows.stock(bot, win, [{ name: 'dirt' }, { name: 'iron_horse_armor' }, { name: 'saddle' }])
  for (const slot of at) await windows.shift(bot, win, slot)
  out.filled = windows.own(bot, win)
  out.dirtKept = windows.carried(bot, win, 'dirt')
  await bot.ticks(5)
  out.saddleBit = saddleBit(got, e)
  out.armorShown = got.armor.get(e.id)
  await windows.shift(bot, win, 0)
  await bot.ticks(5)
  out.unsaddled = windows.own(bot, win)
  out.saddleBitOff = saddleBit(got, e)
  const again = await windows.stock(bot, win, [{ name: 'saddle' }])
  await windows.shift(bot, win, again[0])
  await windows.close(bot, win)
  await bot.hold(null)
  out.seated = await ride.mount(bot, got, e)
  out.keyOpens = await windows.openRidden(bot, win)
  out.keySlots = win.open && win.open.slots
  await windows.close(bot, win)
  out.carried = (await ride.ride(bot, got, e)).carried
  out.drops = await dropped(bot, 'horse')
  return out
}

async function donkey(bot, got, win) {
  const out = {}
  const e = await tamed(bot, got, 'donkey')
  await ride.use(bot, e, 'chest')
  out.chestShown = got.meta.get(`${e.id}:${KEY_CHEST}`) === true
  out.opens = await windows.openByClick(bot, win, e)
  out.slots = win.open && win.open.slots
  const at = await windows.stock(bot, win, [{ name: 'stone', count: 64 }, { name: 'iron_horse_armor' }, { name: 'saddle' }, { name: 'diamond_sword', nbt: windows.named('Keepsake') }])
  for (const slot of at) await windows.shift(bot, win, slot)
  out.filled = windows.own(bot, win)
  await windows.close(bot, win)
  out.reopens = await windows.openByClick(bot, win, e)
  out.kept = windows.own(bot, win)
  await windows.close(bot, win)
  out.drops = await dropped(bot, 'donkey')
  return out
}

async function llama(bot, got, win) {
  const out = {}
  const e = await tamed(bot, got, 'llama')
  await ride.use(bot, e, 'red_carpet')
  out.swag = got.meta.get(`${e.id}:${KEY_SWAG}`)
  await ride.use(bot, e, 'chest')
  out.chestShown = got.meta.get(`${e.id}:${KEY_CHEST}`) === true
  out.opens = await windows.openByClick(bot, win, e)
  // The strength, and with it the chest size, is rolled.
  out.chestRows = !!win.open && (win.open.slots - 2) % 3 === 0 && win.open.slots >= 5
  const at = await windows.stock(bot, win, [{ name: 'saddle' }])
  await windows.shift(bot, win, at[0])
  out.head = windows.own(bot, win).split(',').slice(0, 2).join(',')
  await windows.shift(bot, win, 1)
  await bot.ticks(5)
  out.swagGone = got.meta.get(`${e.id}:${KEY_SWAG}`)
  await windows.close(bot, win)
  await ride.mount(bot, got, e)
  out.steered = (await ride.ride(bot, got, e)).carried
  out.drops = await dropped(bot, 'llama')
  return out
}

const SCENARIOS = { horse, donkey, llama }

run(async (bot, facts) => {
  const only = process.argv[4]
  const got = ride.listen(bot)
  const win = windows.watchWindows(bot)
  listenEquipment(bot, got)
  await bot.cmd('difficulty easy')
  await bot.cmd('gamerule doMobSpawning false')
  await bot.cmd('gamerule doDaylightCycle false')
  await bot.cmd('gamerule doWeatherCycle false')
  for (const [name, scenario] of Object.entries(SCENARIOS)) {
    if (only && name !== only) continue
    await reset(bot)
    facts[name] = await scenario(bot, got, win)
  }
  await reset(bot)
}, 900000)
