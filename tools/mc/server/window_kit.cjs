'use strict'
// The mount window as a bot sees it: opening, shift-clicking and reading the slots.
const SNEAK_PRESS = 0
const SNEAK_RELEASE = 1
const OPEN_INVENTORY = 7
const SHIFT_CLICK = 1
const HOTBAR_IN_INVENTORY = 36
const STALE = 77

function watchWindows(bot) {
  const win = { open: null, items: [], state: 0, fulls: 0 }
  bot.client.on('open_horse_window', (d) => { win.open = { id: d.windowId, slots: d.nbSlots, entity: d.entityId } })
  bot.client.on('window_items', (d) => {
    if (!win.open || d.windowId !== win.open.id) return
    win.items = d.items
    win.state = d.stateId
    win.fulls++
  })
  bot.client.on('close_window', () => { win.open = null })
  return win
}

function sneak(bot, on) {
  bot.client.write('entity_action', { entityId: bot.state.me, actionId: on ? SNEAK_PRESS : SNEAK_RELEASE, jumpBoost: 0 })
}

const click = (bot, win, slot, mode, stateId) => bot.client.write('window_click',
  { windowId: win.open.id, stateId, slot, mouseButton: 0, mode, changedSlots: [], cursorItem: { present: false } })

// A click with a stale state id makes the server send the whole window.
async function refresh(bot, win) {
  if (!win.open) return
  const before = win.fulls
  click(bot, win, -1, 0, win.state + STALE)
  await bot.until(() => win.fulls > before, 40)
}

async function shift(bot, win, slot) {
  if (!win.open) return
  click(bot, win, slot, SHIFT_CLICK, win.state)
  await bot.ticks(5)
  await refresh(bot, win)
}

async function opened(bot, win) {
  const ok = !!(await bot.until(() => win.open && win.items.length, 40))
  await bot.ticks(5)
  return ok
}

// Sneak click on the mount with an empty hand.
async function openByClick(bot, win, e) {
  win.open = null
  win.items = []
  await bot.hold(null)
  await bot.stand(e.x - 1.5, bot.state.pos.y, e.z, -90)
  sneak(bot, true)
  bot.client.write('use_entity', { target: e.id, mouse: 0, hand: 0, sneaking: true })
  const ok = await opened(bot, win)
  sneak(bot, false)
  await bot.ticks(5)
  return ok
}

// The inventory key while riding.
async function openRidden(bot, win) {
  win.open = null
  win.items = []
  bot.client.write('entity_action', { entityId: bot.state.me, actionId: OPEN_INVENTORY, jumpBoost: 0 })
  return opened(bot, win)
}

async function close(bot, win) {
  if (!win.open) return
  bot.client.write('close_window', { windowId: win.open.id })
  win.open = null
  await bot.ticks(5)
}

const describe = (bot, item) => {
  if (!item || !item.present) return '-'
  const label = item.nbtData?.value?.display?.value?.Name?.value
  return `${bot.data.items[item.itemId].name}x${item.itemCount}${label ? ' ' + JSON.parse(label).text : ''}`
}

// The mount's own slots as one string.
const own = (bot, win) => win.open ? win.items.slice(0, win.open.slots).map((i) => describe(bot, i)).join(',') : 'closed'

// How many of an item lie in the player's part of the window.
const carried = (bot, win, name) => win.open ? win.items.slice(win.open.slots).filter((i) => i.present && bot.data.items[i.itemId].name === name).length : -1

// Puts items into the hotbar and answers the window slot of each.
async function stock(bot, win, items) {
  for (let i = 0; i < 9; i++) {
    const it = items[i]
    bot.client.write('set_creative_slot', { slot: HOTBAR_IN_INVENTORY + i, item: it ? { present: true, itemId: bot.data.itemsByName[it.name].id, itemCount: it.count || 1, nbtData: it.nbt } : { present: false } })
  }
  await bot.ticks(5)
  await refresh(bot, win)
  return items.map((_, i) => win.open.slots + 27 + i)
}

const named = (text) => ({ type: 'compound', name: '', value: { display: { type: 'compound', value: { Name: { type: 'string', value: JSON.stringify({ text }) } } } } })

module.exports = { watchWindows, openByClick, openRidden, close, shift, own, carried, stock, named }
