// SPDX-License-Identifier: MPL-2.0
// Client side of the container gate: what a vanilla client sees of windows, and the actions it can take on them.
'use strict'
const path = require('path')
const root = process.env.MCBOT_MODULES || '/root/firn/tools/mcserver/node_modules'
const mc = require(path.join(root, 'minecraft-protocol'))
const data = require(path.join(root, 'minecraft-data'))('1.20.1')

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

function plainNbt(tag) {
  if (!tag || !tag.value || !Object.keys(tag.value).length) return ''
  const walk = (t) => {
    if (t.type === 'compound') return Object.fromEntries(Object.keys(t.value).sort().map((k) => [k, walk(t.value[k])]))
    if (t.type === 'list') return t.value.value.map((v) => walk({ type: t.value.type, value: v }))
    return t.value
  }
  return JSON.stringify(walk(tag))
}

const label = (it) => (it && it.present ? `${data.items[it.itemId].name}*${it.itemCount}${plainNbt(it.nbtData)}` : null)

async function startBot(name) {
  const [host, port] = process.argv.slice(2)
  const c = mc.createClient({ host, port: parseInt(port, 10), username: name, auth: 'offline', version: '1.20.1', hideErrors: true })
  const w = { id: 0, open: null, slots: [], cursor: null, stateId: 0, fulls: 0, props: {}, blocks: new Map(), drops: new Map(), entities: new Set(), errors: [] }
  const bot = { c, w, pos: null, base: null, seq: 0, spawned: false }
  c.on('error', (e) => w.errors.push(String(e.message)))
  c.on('kick_disconnect', (p) => w.errors.push('kick ' + p.reason))
  c.on('packet', (d, meta) => { if (meta.state === 'play') onPacket(bot, d, meta.name) })
  for (let i = 0; i < 400 && !bot.spawned; i++) await sleep(50)
  await sleep(3000)
  bot.base = { x: Math.floor(bot.pos.x), y: Math.floor(bot.pos.y), z: Math.floor(bot.pos.z) }
  return bot
}

const key = (p) => `${p.x},${p.y},${p.z}`

function onPacket(bot, d, name) {
  const { c, w } = bot
  if (name === 'position') {
    if (!bot.pos) bot.pos = { x: d.x, y: d.y, z: d.z }
    c.write('teleport_confirm', { teleportId: d.teleportId })
    c.write('position_look', { x: bot.pos.x, y: bot.pos.y, z: bot.pos.z, yaw: 0, pitch: 0, onGround: true })
    bot.spawned = true
  } else if (name === 'open_window') {
    w.id = d.windowId
    w.open = { type: d.inventoryType, title: titleKey(d.windowTitle) }
    w.props = {}
  } else if (name === 'close_window') {
    w.id = 0
    w.open = null
  } else if (name === 'window_items' && d.windowId === w.id) {
    w.stateId = d.stateId
    w.slots = d.items.map(label)
    w.cursor = label(d.carriedItem)
    w.fulls++
  } else if (name === 'set_slot') {
    if (d.windowId === -1 && d.slot === -1) w.cursor = label(d.item)
    else if (d.windowId === w.id) { w.stateId = d.stateId; w.slots[d.slot] = label(d.item) }
  } else if (name === 'craft_progress_bar' && d.windowId === w.id) {
    w.props[d.property] = d.value
  } else if (name === 'block_change') {
    w.blocks.set(key(d.location), d.type)
  } else if (name === 'multi_block_change') {
    for (const r of d.records) {
      const v = BigInt(r)
      const at = Number(v & 0xfffn)
      const cc = d.chunkCoordinates
      w.blocks.set(key({ x: cc.x * 16 + ((at >> 8) & 15), y: cc.y * 16 + (at & 15), z: cc.z * 16 + ((at >> 4) & 15) }), Number(v >> 12n))
    }
  } else if (name === 'spawn_entity' && d.type === data.entitiesByName.item.id) {
    w.entities.add(d.entityId)
  } else if (name === 'entity_metadata' && w.entities.has(d.entityId) && !w.drops.has(d.entityId)) {
    const slot = d.metadata.find((m) => m.key === 8)
    if (slot && slot.value.present) w.drops.set(d.entityId, { name: data.items[slot.value.itemId].name, n: slot.value.itemCount })
  }
}

function titleKey(json) {
  try { return JSON.parse(json).translate || json } catch (e) { return json }
}

const stateName = (id) => {
  const b = data.blocksByStateId[id]
  if (!b) return `state${id}`
  let rest = id - b.minStateId
  const parts = []
  for (let i = (b.states || []).length - 1; i >= 0; i--) {
    const s = b.states[i]
    const v = rest % s.num_values
    rest = Math.floor(rest / s.num_values)
    parts.unshift(`${s.name}=${s.type === 'bool' ? (v === 0 ? 'true' : 'false') : s.values ? s.values[v] : v}`)
  }
  return parts.length ? `${b.name}[${parts.join(',')}]` : b.name
}

function api(bot) {
  const { c, w } = bot
  const at = (x, y, z) => ({ x: bot.base.x + x, y: bot.base.y + y, z: bot.base.z + z })
  const wire = (item, count, nbtData) => (item ? { present: true, itemId: data.itemsByName[item].id, itemCount: count, nbtData } : { present: false })

  // A click the server must answer with the whole window, so the state seen next is the server's.
  async function sync() {
    const before = w.fulls
    c.write('window_click', { windowId: w.id, stateId: w.stateId + 77, slot: -1, mouseButton: 0, mode: 0, changedSlots: [], cursorItem: { present: false } })
    for (let i = 0; i < 100 && w.fulls === before; i++) await sleep(30)
    await sleep(150)
  }

  async function click(slot, button, mode) {
    c.write('window_click', { windowId: w.id, stateId: w.stateId, slot, mouseButton: button, mode, changedSlots: [], cursorItem: { present: false } })
    await sleep(70)
  }

  return {
    sync,
    click,
    left: (s) => click(s, 0, 0),
    right: (s) => click(s, 1, 0),
    shift: (s) => click(s, 0, 1),
    double: (s) => click(s, 0, 6),
    async drag(button, slots) {
      const type = button === 0 ? 0 : 4
      await click(-999, type, 5)
      for (const s of slots) await click(s, type + 1, 5)
      await click(-999, type + 2, 5)
    },
    // Creative: slot of the player inventory window.
    async give(slot, item, count, nbtData) {
      c.write('set_creative_slot', { slot, item: wire(item, count, nbtData) })
      await sleep(70)
    },
    async hold(slot) {
      c.write('held_item_slot', { slotId: slot - 36 })
      await sleep(70)
    },
    // Right click on a face of the block at the offset (1 = top): places the held block or opens a window.
    async use(x, y, z, face) {
      c.write('block_place', { hand: 0, location: at(x, y, z), direction: face === undefined ? 1 : face, cursorX: 0.5, cursorY: 0.5, cursorZ: 0.5, insideBlock: false, sequence: ++bot.seq })
      await sleep(400)
    },
    async dig(x, y, z) {
      c.write('block_dig', { status: 0, location: at(x, y, z), face: 1, sequence: ++bot.seq })
      await sleep(600)
    },
    async close() {
      c.write('close_window', { windowId: w.id })
      w.id = 0
      w.open = null
      await sleep(300)
      await sync()
    },
    block: (x, y, z) => stateName(w.blocks.get(key(at(x, y, z)))),
    window: () => (w.open ? { ...w.open, size: w.slots.length } : null),
    contents: () => ({ slots: w.slots.map((s, i) => (s ? `${i}:${s}` : null)).filter(Boolean).join(' '), cursor: w.cursor }),
  }
}

module.exports = { startBot, api, sleep }
