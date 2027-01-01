'use strict'
// Villager professions and trading. `node bot_mobvillager.cjs host port [scenario]`, judged by mob_group_run.sh.
const { run } = require('./mob_kit.cjs')
const { reset, summonAt } = require('./mob_watch.cjs')

const DATA_KEY = 18
const POSE_KEY = 6
const SLEEPING = 2
const HOTBAR_SLOT = 36
const RESULT_SLOT = 2
const SHIFT_CLICK = 1
const PROFESSIONS = { none: 0, cartographer: 3, mason: 10 }

// Keeps what the server says about villagers and the trading window.
function observe(bot) {
  const seen = { data: new Map(), offers: null, window: 0, slots: new Map(), pose: new Map() }
  bot.client.on('entity_metadata', (d) => {
    for (const m of d.metadata) {
      if (m.key === DATA_KEY && m.value && m.value.villagerProfession !== undefined) seen.data.set(d.entityId, m.value)
      if (m.key === POSE_KEY) seen.pose.set(d.entityId, m.value)
    }
  })
  bot.client.on('open_window', (d) => { seen.window = d.windowId; seen.slots.clear() })
  bot.client.on('trade_list', (d) => { seen.offers = d })
  bot.client.on('window_items', (d) => { if (d.windowId === seen.window) d.items.forEach((item, i) => seen.slots.set(i, item)) })
  bot.client.on('set_slot', (d) => { if (d.windowId === seen.window) seen.slots.set(d.slot, d.item) })
  return seen
}

const name = (bot, item) => (item && item.present ? `${bot.data.items[item.itemId].name}x${item.itemCount}` : '-')

// Vanilla draws the order of the two offers, so the lines are sorted.
function describe(bot, list) {
  if (!list) return 'no list'
  return list.trades.map((t) => [name(bot, t.inputItem1), name(bot, t.inputItem2), name(bot, t.outputItem), t.nbTradeUses, t.maximumNbTradeUses,
    t.xp, t.specialPrice, Math.round(t.priceMultiplier * 100), t.demand].join(' ')).sort().join(' | ')
}

// A villager in a glass cell with the job block as part of the wall.
async function cell(bot, block) {
  const g = bot.state.ground
  await bot.cmd(`fill 2 ${g} -1 4 ${g + 1} 1 minecraft:glass`, 400)
  await bot.cmd(`fill 3 ${g} 0 3 ${g + 1} 0 minecraft:air`, 400)
  const e = await summonAt(bot, 'villager', 3.5, 0.5)
  await bot.cmd(`setblock 4 ${g} 0 minecraft:${block}`, 300)
  return e
}

const professionOf = (seen, e) => (seen.data.get(e.id) || { villagerProfession: PROFESSIONS.none }).villagerProfession

async function trade(bot, seen, e) {
  seen.offers = null
  bot.interact(e)
  await bot.until(() => seen.offers, 60)
  return seen.offers
}

async function close(bot, seen) {
  bot.client.write('close_window', { windowId: seen.window })
  await bot.ticks(60)
}

// Pays with the item of the first slot of the offer that takes `pay` and shift-clicks the result.
async function buy(bot, seen, pay, count) {
  bot.client.write('set_creative_slot', { slot: HOTBAR_SLOT, item: { present: true, itemId: bot.data.itemsByName[pay].id, itemCount: count } })
  await bot.ticks(5)
  const index = seen.offers.trades.findIndex((t) => name(bot, t.inputItem1).startsWith(pay + 'x'))
  bot.client.write('select_trade', { slot: index })
  await bot.ticks(10)
  const result = name(bot, seen.slots.get(RESULT_SLOT))
  bot.client.write('window_click', { windowId: seen.window, stateId: 0, slot: RESULT_SLOT, mouseButton: 0, mode: SHIFT_CLICK, changedSlots: [], cursorItem: { present: false } })
  await bot.ticks(20)
  return result
}

// Emeralds in the player part of the window (slots 3..38).
function emeralds(bot, seen) {
  let total = 0
  for (const [slot, item] of seen.slots) if (slot > RESULT_SLOT && item.present && bot.data.items[item.itemId].name === 'emerald') total += item.itemCount
  return total
}

async function hired(bot, seen, block, profession) {
  await reset(bot)
  await bot.cmd('time set 3000', 300)
  await bot.cmd('clear MobBot', 300)
  const e = await cell(bot, block)
  await bot.until(() => professionOf(seen, e) === profession, 600)
  return e
}

async function professions(bot, seen) {
  const got = {}
  for (const [block, job] of [['stonecutter', 'mason'], ['cartography_table', 'cartographer']]) {
    const e = await hired(bot, seen, block, PROFESSIONS[job])
    const data = seen.data.get(e.id) || {}
    got[job] = `${data.villagerProfession} level ${data.level} type ${data.villagerType}`
    const list = await trade(bot, seen, e)
    got[`${job}Offers`] = describe(bot, list)
    await close(bot, seen)
  }
  return got
}

async function lostJob(bot, seen) {
  const e = await hired(bot, seen, 'stonecutter', PROFESSIONS.mason)
  const got = { hired: professionOf(seen, e) === PROFESSIONS.mason }
  await bot.cmd(`setblock 4 ${bot.state.ground} 0 minecraft:glass`, 300)
  got.unemployedAgain = !!(await bot.until(() => professionOf(seen, e) === PROFESSIONS.none, 600))
  return got
}

async function career(bot, seen) {
  const e = await hired(bot, seen, 'stonecutter', PROFESSIONS.mason)
  await trade(bot, seen, e)
  const got = { result: await buy(bot, seen, 'clay_ball', 64) }
  got.emeralds = emeralds(bot, seen)
  await close(bot, seen)
  await bot.until(() => (seen.data.get(e.id) || {}).level === 2, 200)
  got.level = (seen.data.get(e.id) || {}).level
  const list = await trade(bot, seen, e)
  got.offerCount = list ? list.trades.length : 0
  got.experience = list ? list.experience : -1
  await close(bot, seen)
  return got
}

// Hitting a villager is remembered and raises that player's prices.
async function grudge(bot, seen) {
  const e = await hired(bot, seen, 'stonecutter', PROFESSIONS.mason)
  await bot.cmd('gamemode survival MobBot', 200)
  await bot.stand(1.5, bot.state.ground, 0.5, -90)
  bot.attack(e)
  await bot.ticks(200)
  const got = { offers: describe(bot, await trade(bot, seen, e)) }
  await close(bot, seen)
  await bot.cmd('gamemode creative MobBot', 200)
  return got
}

// What stays of the trades across a reload; use counters and demand also move with vanilla's restocking.
const goods = (bot, list) => (list ? list.trades.map((t) => [name(bot, t.inputItem1), name(bot, t.outputItem)].join('>')).sort().join(' | ') : 'no list')

// Far enough away the villager's chunk unloads (Firn reads it back from its record, vanilla keeps the spawn chunks).
async function reload(bot, seen) {
  const e = await hired(bot, seen, 'stonecutter', PROFESSIONS.mason)
  await trade(bot, seen, e)
  await buy(bot, seen, 'clay_ball', 64)
  await close(bot, seen)
  await bot.until(() => (seen.data.get(e.id) || {}).level === 2, 200)
  const first = await trade(bot, seen, e)
  const before = goods(bot, first)
  await close(bot, seen)
  await bot.cmd('tp MobBot 600 ' + bot.state.ground + ' 0', 1000)
  await bot.ticks(200)
  await bot.cmd('tp MobBot 0 ' + bot.state.ground + ' 0', 1000)
  const back = await bot.until(() => bot.of('villager').find((v) => !v.gone), 600)
  console.error(`reload: id before ${e.id}, after ${back && back.id}`)
  await bot.ticks(20)
  const list = back ? await trade(bot, seen, back) : null
  const got = { offerCount: list ? list.trades.length : 0, sameGoods: goods(bot, list) === before, level: list ? list.villagerLevel : 0 }
  await close(bot, seen)
  return got
}

// At night a villager lies down in the bed next to it and gets up in the morning.
async function bed(bot, seen) {
  await reset(bot)
  await bot.cmd('time set 3000', 300)
  const g = bot.state.ground
  await bot.cmd(`setblock 4 ${g} 0 minecraft:red_bed[part=foot,facing=east]`, 300)
  await bot.cmd(`setblock 5 ${g} 0 minecraft:red_bed[part=head,facing=east]`, 300)
  const e = await summonAt(bot, 'villager', 2.5, 0.5)
  await bot.ticks(120)
  await bot.cmd('time set 13000', 300)
  const got = { sleeps: !!(await bot.until(() => seen.pose.get(e.id) === SLEEPING, 600)) }
  await bot.cmd('time set 1000', 300)
  got.wakes = !!(await bot.until(() => seen.pose.get(e.id) !== SLEEPING, 200))
  return got
}

// The trader's stock is drawn at random; its shape is the same on both servers.
async function wanderer(bot, seen) {
  await reset(bot)
  await bot.cmd('time set 3000', 300)
  await bot.cmd('clear MobBot', 300)
  const e = await summonAt(bot, 'wandering_trader', 2.5, 0.5)
  const list = await trade(bot, seen, e)
  if (!list) return { opened: false }
  const got = {
    offers: list.trades.length,
    level: list.villagerLevel,
    experience: list.experience,
    regular: list.isRegularVillager,
    restocks: list.canRestock,
    paidInEmeralds: list.trades.every((t) => name(bot, t.inputItem1).startsWith('emeraldx') && name(bot, t.inputItem2) === '-'),
    distinct: new Set(list.trades.map((t) => name(bot, t.outputItem))).size === list.trades.length,
  }
  await close(bot, seen)
  return got
}

const SCENARIOS = { professions, lostJob, career, grudge, reload, bed, wanderer }

run(async (bot, facts) => {
  const seen = observe(bot)
  const only = process.argv[4]
  for (const [group, scenario] of Object.entries(SCENARIOS)) {
    if (!only || only === group) facts[group] = await scenario(bot, seen)
  }
}, 900000)
