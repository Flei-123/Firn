// SPDX-License-Identifier: MPL-2.0
// Protocol 763 (1.20.1) wire of the container bot: what a vanilla client sees of windows, and the packets it sends.
'use strict'
const path = require('path')
const root = process.env.MCBOT_MODULES || '/root/firn/tools/mcserver/node_modules'
const mc = require(path.join(root, 'minecraft-protocol'))
const data = require(path.join(root, 'minecraft-data'))('1.20.1')
const { newWindowState, posKey, stateString, waitSpawn } = require('./box_api.cjs')
const { itemSeen, itemGone, itemPicked } = require('./box_drop_count.cjs')
const { createTick, tickWire } = require('../botlib/server_tick.cjs')

// Out of reach: vanilla acknowledges a dig there without touching any block of a scenario.
const PING_HEIGHT = 40

function plainNbt(tag) {
  if (!tag || !tag.value || !Object.keys(tag.value).length) return ''
  const walk = (t) => {
    if (t.type === 'compound') return Object.fromEntries(Object.keys(t.value).sort().map((k) => [k, walk(t.value[k])]))
    if (t.type === 'list') return t.value.value.map((v) => walk({ type: t.value.type, value: v }))
    return t.value
  }
  return JSON.stringify(walk(tag))
}

const enchantments = (pairs) => pairs.map(([id, lvl]) => ({ id: { type: 'string', value: `minecraft:${id}` }, lvl: { type: 'short', value: lvl } }))

const label = (it) => (it && it.present ? `${data.items[it.itemId].name}*${it.itemCount}${plainNbt(it.nbtData)}` : null)

// listen(client) runs before the first packet: what arrives during login is gone once startBot has resolved.
async function startBot(name, listen) {
  const [host, port] = process.argv.slice(2)
  const c = mc.createClient({ host, port: parseInt(port, 10), username: name, auth: 'offline', version: '1.20.1', hideErrors: true })
  const w = newWindowState()
  const bot = { c, w, pos: null, base: null, seq: 0, spawned: false, stateName, wire: wireOf(c) }
  if (listen) listen(c)
  const overhead = () => ({ x: Math.floor(bot.pos.x), y: Math.floor(bot.pos.y) + PING_HEIGHT, z: Math.floor(bot.pos.z) })
  bot.tick = createTick(tickWire(c, overhead), { nextSequence: () => ++bot.seq, onTimeout: () => w.errors.push('no acknowledgement from the server') })
  c.on('error', (e) => w.errors.push(String(e.message)))
  c.on('kick_disconnect', (p) => w.errors.push('kick ' + p.reason))
  c.on('packet', (d, meta) => { if (meta.state === 'play') onPacket(bot, d, meta.name) })
  return waitSpawn(bot)
}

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
  } else if (name === 'entity_effect') {
    w.effects = [...(w.effects || []), [d.effectId, d.amplifier, d.duration]]
  } else if (name === 'experience') {
    w.level = d.level
    w.xpTotal = d.totalExperience
  } else if (name === 'update_health') {
    w.health = d.health
  } else if (name === 'world_event') {
    w.worldEvents = [...(w.worldEvents || []), d.effectId]
  } else if (name === 'craft_progress_bar' && d.windowId === w.id) {
    w.props[d.property] = d.value
  } else if (name === 'block_change') {
    w.blocks.set(posKey(d.location), d.type)
  } else if (name === 'multi_block_change') {
    for (const r of d.records) {
      const v = BigInt(r)
      const at = Number(v & 0xfffn)
      const cc = d.chunkCoordinates
      w.blocks.set(posKey({ x: cc.x * 16 + ((at >> 8) & 15), y: cc.y * 16 + (at & 15), z: cc.z * 16 + ((at >> 4) & 15) }), Number(v >> 12n))
    }
  } else if (name === 'spawn_entity' && d.type === data.entitiesByName.item.id) {
    w.entities.add(d.entityId)
  } else if (name === 'entity_metadata' && w.entities.has(d.entityId)) {
    const slot = d.metadata.find((m) => m.key === 8)
    if (slot && slot.value.present) itemSeen(w, d.entityId, data.items[slot.value.itemId].name, slot.value.itemCount)
  } else if (name === 'entity_destroy') {
    for (const id of d.entityIds) itemGone(w, id)
  } else if (name === 'collect') {
    itemPicked(w, d.collectedEntityId, d.pickupItemCount)
  } else if (name === 'update_time') {
    w.age = Number(d.age)
  }
}

function titleKey(json) {
  try { return JSON.parse(json).translate || json } catch (e) { return json }
}

const stateName = (id) => {
  const b = data.blocksByStateId[id]
  if (!b) return `state${id}`
  let rest = id - b.minStateId
  const properties = {}
  for (let i = (b.states || []).length - 1; i >= 0; i--) {
    const s = b.states[i]
    const v = rest % s.num_values
    rest = Math.floor(rest / s.num_values)
    properties[s.name] = s.type === 'bool' ? (v === 0 ? 'true' : 'false') : s.values ? s.values[v] : v
  }
  return stateString(b.name, Object.fromEntries(Object.entries(properties).reverse()))
}

const nbtOf = (tag) => {
  if (!tag) return undefined
  const value = {}
  if (tag.damage !== undefined) value.Damage = { type: 'int', value: tag.damage }
  if (tag.enchantments) {
    value.Enchantments = { type: 'list', value: { type: 'compound', value: enchantments(tag.enchantments) } }
  }
  if (tag.stored) value.StoredEnchantments = { type: 'list', value: { type: 'compound', value: enchantments(tag.stored) } }
  if (tag.potion) value.Potion = { type: 'string', value: `minecraft:${tag.potion}` }
  if (tag.repairCost) value.RepairCost = { type: 'int', value: tag.repairCost }
  return { type: 'compound', name: '', value }
}

const slotOf = (item, count, tag) => (item ? { present: true, itemId: data.itemsByName[item].id, itemCount: count, nbtData: nbtOf(tag) } : { present: false })

function wireOf(c) {
  return {
    click: (windowId, stateId, slot, button, mode) => c.write('window_click', { windowId, stateId, slot, mouseButton: button, mode, changedSlots: [], cursorItem: { present: false } }),
    give: (slot, item, count, tag) => c.write('set_creative_slot', { slot, item: slotOf(item, count, tag) }),
    hold: (slotId) => c.write('held_item_slot', { slotId }),
    use: (location, direction, sequence) => c.write('block_place', { hand: 0, location, direction, cursorX: 0.5, cursorY: 0.5, cursorZ: 0.5, insideBlock: false, sequence }),
    dig: (location, sequence, status) => c.write('block_dig', { status, location, face: 1, sequence }),
    command: (command) => c.write('chat_command', { command, timestamp: BigInt(Date.now()), salt: 0n, argumentSignatures: [], messageCount: 0, acknowledged: Buffer.alloc(3) }),
    closeWindow: (windowId) => c.write('close_window', { windowId }),
    button: (windowId, id) => c.write('enchant_item', { windowId, enchantment: id }),
    rename: (name) => c.write('name_item', { name }),
    beacon: (primary, secondary) => c.write('set_beacon_effect', { primary_effect: primary, secondary_effect: secondary }),
    useItem: (sequence) => c.write('use_item', { hand: 0, sequence }),
  }
}

module.exports = { startBot, stateName, plainNbt }
