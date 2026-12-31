// SPDX-License-Identifier: MPL-2.0
// Protocol 777 (26.3) wire of the container bot; names and ids come from the data generator reports of the vanilla jar (MC_REPORTS).
'use strict'
const fs = require('fs')
const path = require('path')
const { connect, varint, str, i16, i64, Cur, readAnonNbt } = require('./wire777.cjs')
const { newWindowState, posKey, stateString, waitSpawn } = require('./box_api.cjs')
const { itemSeen, itemGone, itemPicked } = require('./box_drop_count.cjs')
const { createTick, CANCEL_DIGGING } = require('../botlib/server_tick.cjs')

// Out of reach: vanilla acknowledges a dig there without touching any block of a scenario.
const PING_HEIGHT = 40

const REPORTS = process.env.MC_REPORTS || '/root/.w5/rep-26.3/out/reports'
const report = (name) => JSON.parse(fs.readFileSync(path.join(REPORTS, name), 'utf8'))

const registries = report('registries.json')
const idsOf = (registry) => Object.fromEntries(Object.entries(registries[registry].entries).map(([k, v]) => [k.replace('minecraft:', ''), v.protocol_id]))
const itemIds = idsOf('minecraft:item')
const itemNames = Object.fromEntries(Object.entries(itemIds).map(([k, v]) => [v, k]))
const ITEM_ENTITY = idsOf('minecraft:entity_type').item
const COMPONENTS = idsOf('minecraft:data_component_type')
const stateNames = new Map()
for (const [name, block] of Object.entries(report('blocks.json'))) {
  for (const s of block.states) stateNames.set(s.id, stateString(name.replace('minecraft:', ''), s.properties || {}))
}

const IN = {
  addEntity: 1, blockAck: 4, removeEntities: 78, setTime: 115, takeItem: 127, blockUpdate: 8, chunkBatchFinished: 11, closeWindow: 17, windowItems: 18, windowData: 19, windowSlot: 20, disconnect: 32,
  keepAlive: 45, openWindow: 60, ping: 62, position: 73, sectionUpdate: 86, cursorItem: 98, entityData: 101,
}
const OUT = {
  teleportConfirm: 0, chatCommand: 7, chunkBatchReceived: 11, tickEnd: 13, click: 18, closeWindow: 19, keepAlive: 28, playerAction: 41, playerLoaded: 44,
  pong: 45, heldSlot: 54, creativeSlot: 57, useItemOn: 66,
}
const CONFIG_REGISTRY_DATA = 7
const ITEM_DATA_INDEX = 8

function readComponent(c, type, out) {
  if (type === COMPONENTS.damage) { out.damage = c.varint(); return }
  if (type !== COMPONENTS.enchantments) throw new Error(`unknown item component ${type}`)
  const n = c.varint()
  out.enchantments = []
  for (let i = 0; i < n; i++) out.enchantments.push([c.varint(), c.varint()])
}

function readSlot(c) {
  const count = c.varint()
  if (!count) return null
  const item = c.varint()
  const added = c.varint()
  const removed = c.varint()
  const components = {}
  for (let i = 0; i < added; i++) readComponent(c, c.varint(), components)
  for (let i = 0; i < removed; i++) c.varint()
  return { name: itemNames[item], count, components }
}

const label = (s) => (s ? `${s.name}*${s.count}${Object.keys(s.components).length ? JSON.stringify(s.components) : ''}` : null)

const f32 = (v) => { const b = Buffer.alloc(4); b.writeFloatBE(v); return b }
const packPos = (p) => i64(BigInt.asIntN(64, (BigInt(p.x & 0x3ffffff) << 38n) | (BigInt(p.z & 0x3ffffff) << 12n) | BigInt(p.y & 0xfff)))

function unpackPos(v) {
  return { x: Number(v >> 38n), y: Number(BigInt.asIntN(12, v)), z: Number(BigInt.asIntN(26, v >> 12n)) }
}

function readVarlong(c) {
  let r = 0n
  for (let shift = 0n; ; shift += 7n) {
    const b = c.u8()
    r |= BigInt(b & 127) << shift
    if (!(b & 128)) return r
  }
}

const handlers = {
  [IN.keepAlive]: (bot, c, body) => bot.send(OUT.keepAlive, body),
  [IN.ping]: (bot, c, body) => bot.send(OUT.pong, body),
  [IN.disconnect]: (bot, c) => bot.w.errors.push('kick ' + JSON.stringify(readAnonNbt(c))),
  [IN.chunkBatchFinished]: (bot) => bot.send(OUT.chunkBatchReceived, f32(20)),
  [IN.position]: onPosition,
  [IN.openWindow]: ({ w }, c) => {
    w.id = c.varint()
    const type = c.varint()
    const title = readAnonNbt(c)
    w.open = { type, title: title.translate || title }
    w.props = {}
  },
  [IN.closeWindow]: ({ w }) => { w.id = 0; w.open = null },
  [IN.windowItems]: ({ w }, c) => {
    if (c.varint() !== w.id) return
    w.stateId = c.varint()
    const n = c.varint()
    w.slots = []
    for (let i = 0; i < n; i++) w.slots.push(label(readSlot(c)))
    w.cursor = label(readSlot(c))
    w.fulls++
  },
  [IN.windowSlot]: ({ w }, c) => {
    if (c.varint() !== w.id) return
    w.stateId = c.varint()
    const slot = c.i16()
    w.slots[slot] = label(readSlot(c))
  },
  [IN.cursorItem]: ({ w }, c) => { w.cursor = label(readSlot(c)) },
  [IN.windowData]: ({ w }, c) => {
    if (c.varint() !== w.id) return
    const property = c.i16()
    w.props[property] = c.i16()
  },
  [IN.blockUpdate]: ({ w }, c) => {
    const pos = unpackPos(c.i64())
    w.blocks.set(posKey(pos), c.varint())
  },
  [IN.sectionUpdate]: onSectionUpdate,
  [IN.addEntity]: ({ w }, c) => {
    const id = c.varint()
    c.at += 16
    if (c.varint() === ITEM_ENTITY) w.entities.add(id)
  },
  [IN.entityData]: ({ w }, c) => {
    const id = c.varint()
    if (!w.entities.has(id) || c.u8() !== ITEM_DATA_INDEX) return
    c.varint()
    const stack = readSlot(c)
    if (stack) itemSeen(w, id, stack.name, stack.count)
  },
  [IN.removeEntities]: ({ w }, c) => { for (let n = c.varint(); n > 0; n--) itemGone(w, c.varint()) },
  [IN.takeItem]: ({ w }, c) => {
    const id = c.varint()
    c.varint()
    itemPicked(w, id, c.varint())
  },
  [IN.setTime]: ({ w }, c) => { w.age = Number(c.i64()) },
  [IN.blockAck]: (bot, c) => bot.onAck(c.varint()),
}

function onSectionUpdate({ w }, c) {
  const section = c.i64()
  const base = { x: Number(section >> 42n) * 16, y: Number(BigInt.asIntN(20, section)) * 16, z: Number(BigInt.asIntN(22, section >> 20n)) * 16 }
  const n = c.varint()
  for (let i = 0; i < n; i++) {
    const v = readVarlong(c)
    const at = Number(v & 0xfffn)
    w.blocks.set(posKey({ x: base.x + ((at >> 8) & 15), y: base.y + (at & 15), z: base.z + ((at >> 4) & 15) }), Number(v >> 12n))
  }
}

function onPosition(bot, c, body) {
  const teleport = c.varint()
  const at = c.at
  // The confirmation echoes position and rotation; the velocity between them is skipped.
  const echo = Buffer.concat([body.subarray(at, at + 24), body.subarray(at + 48, at + 56)])
  bot.send(OUT.teleportConfirm, Buffer.concat([varint(teleport), echo]))
  if (bot.spawned) return
  bot.pos = { x: c.f64(), y: c.f64(), z: c.f64() }
  bot.spawned = true
  bot.send(OUT.playerLoaded, Buffer.alloc(0))
  setInterval(() => bot.send(OUT.tickEnd, Buffer.alloc(0)), 50)
}

function componentBytes(tag, enchantmentIds) {
  const parts = []
  if (tag && tag.damage !== undefined) parts.push([COMPONENTS.damage, varint(tag.damage)])
  if (tag && tag.enchantments) {
    const list = tag.enchantments.map(([name, level]) => Buffer.concat([varint(enchantmentIds[name]), varint(level)]))
    parts.push([COMPONENTS.enchantments, Buffer.concat([varint(list.length), ...list])])
  }
  return parts
}

function slotBytes(item, count, tag, enchantmentIds) {
  if (!item) return varint(0)
  const parts = componentBytes(tag, enchantmentIds)
  const added = parts.map(([type, data]) => Buffer.concat([varint(type), varint(data.length), data]))
  return Buffer.concat([varint(count), varint(itemIds[item]), varint(parts.length), varint(0), ...added])
}

function wireOf(bot, enchantmentIds) {
  const send = (id, ...parts) => bot.send(id, Buffer.concat(parts))
  return {
    // Nothing is predicted (no changed slots, empty cursor), so the server has to send every difference.
    click: (windowId, stateId, slot, button, mode) => send(OUT.click, varint(windowId), varint(stateId), i16(slot), Buffer.from([button]), varint(mode), varint(0), Buffer.from([0])),
    give: (slot, item, count, tag) => send(OUT.creativeSlot, i16(slot), slotBytes(item, count, tag, enchantmentIds)),
    hold: (slot) => send(OUT.heldSlot, i16(slot)),
    use: (pos, face, sequence) => send(OUT.useItemOn, varint(0), packPos(pos), varint(face), f32(0.5), f32(0.5), f32(0.5), Buffer.from([0, 0]), varint(sequence)),
    dig: (pos, sequence, status) => send(OUT.playerAction, varint(status), packPos(pos), Buffer.from([1]), varint(sequence)),
    command: (text) => send(OUT.chatCommand, str(text)),
    closeWindow: (windowId) => send(OUT.closeWindow, varint(windowId)),
  }
}

function readRegistry(body, enchantmentIds) {
  const c = new Cur(body)
  if (c.string() !== 'minecraft:enchantment') return
  const n = c.varint()
  for (let i = 0; i < n; i++) {
    enchantmentIds[c.string().replace('minecraft:', '')] = i
    if (c.u8()) readAnonNbt(c)
  }
}

async function startBot(name) {
  const [host, port] = process.argv.slice(2)
  const enchantmentIds = {}
  const bot = { w: newWindowState(), pos: null, base: null, seq: 0, spawned: false, stateName: (id) => stateNames.get(id) || `state${id}` }
  bot.wire = wireOf(bot, enchantmentIds)
  const overhead = () => ({ x: Math.floor(bot.pos.x), y: Math.floor(bot.pos.y) + PING_HEIGHT, z: Math.floor(bot.pos.z) })
  const tickWire = { dig: (sequence) => bot.wire.dig(overhead(), sequence, CANCEL_DIGGING), onAck: (listener) => { bot.onAck = listener } }
  bot.tick = createTick(tickWire, { nextSequence: () => ++bot.seq, onTimeout: () => bot.w.errors.push('no acknowledgement from the server') })
  const link = connect({
    host, port: parseInt(port, 10), name, echoPacks: true,
    onConfig: (id, body) => { if (id === CONFIG_REGISTRY_DATA) readRegistry(body, enchantmentIds) },
    onPlay: (id, body) => { if (handlers[id]) handlers[id](bot, new Cur(body), body) },
    onClose: () => bot.w.errors.push('connection closed'),
  })
  bot.send = link.send
  return waitSpawn(bot)
}

module.exports = { startBot }
