// SPDX-License-Identifier: MPL-2.0
// What the container bot can do, independent of the protocol: a wire (box_wire763/777) supplies `bot.wire`, `bot.stateName` and fills `bot.w`.
'use strict'

const { newDropState } = require('./box_drop_count.cjs')

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
// Ticks until what a packet caused (block updates, new entities and their data) has arrived.
const SETTLE_TICKS = 4
const TICKS_PER_SECOND = 20
const SPAWN_TICKS = 60
const SPAWN_LIMIT_POLLS = 2400
const SYNC_LIMIT_POLLS = 2000

const newWindowState = () => ({ id: 0, open: null, slots: [], cursor: null, stateId: 0, fulls: 0, props: {}, blocks: new Map(), drops: newDropState(), entities: new Set(), age: 0, errors: [] })

const posKey = (p) => `${p.x},${p.y},${p.z}`

function stateString(name, properties) {
  const parts = Object.entries(properties).map(([k, v]) => `${k}=${v}`)
  return parts.length ? `${name}[${parts.join(',')}]` : name
}

function api(bot) {
  const { w, wire } = bot
  const at = (x, y, z) => ({ x: bot.base.x + x, y: bot.base.y + y, z: bot.base.z + z })

  async function ticks(n) {
    for (let i = 0; i < n; i++) await bot.tick()
  }
  const settle = () => ticks(SETTLE_TICKS)

  // A click the server must answer with the whole window, so the state seen next is the server's.
  async function sync() {
    const before = w.fulls
    wire.click(w.id, w.stateId + 77, -1, 0, 0)
    for (let i = 0; i < SYNC_LIMIT_POLLS && w.fulls === before; i++) await sleep(30)
    await settle()
  }

  async function click(slot, button, mode) {
    wire.click(w.id, w.stateId, slot, button, mode)
    await sleep(70)
  }

  return {
    sync,
    click,
    ticks,
    settle,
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
    // Creative: slot of the player inventory window. `tag` is {damage, enchantments: [[name, level]]}.
    async give(slot, item, count, tag) {
      wire.give(slot, item, count, tag)
      await sleep(70)
    },
    async hold(slot) {
      wire.hold(slot - 36)
      await sleep(70)
    },
    // Right click on a face of the block at the offset (1 = top): places the held block or opens a window.
    async use(x, y, z, face) {
      wire.use(at(x, y, z), face === undefined ? 1 : face, ++bot.seq)
      await settle()
    },
    async dig(x, y, z) {
      wire.dig(at(x, y, z), ++bot.seq, 0)
      await settle()
    },
    async mine(x, y, z, millis) {
      wire.dig(at(x, y, z), ++bot.seq, 0)
      // Breaking time is counted in server ticks, so hold for ticks and not for wall time.
      await ticks(Math.ceil(millis * TICKS_PER_SECOND / 1000))
      wire.dig(at(x, y, z), ++bot.seq, 2)
      await settle()
    },
    // Teleports along x; offsets of later calls count from the new spot.
    async move(dx) {
      // The reply to the teleport repeats this position, so it must already be the target.
      bot.pos = { ...bot.pos, x: bot.pos.x + dx }
      bot.base.x += dx
      wire.command(`tp @s ~${dx} ~ ~`)
      await settle()
    },
    async command(text) {
      wire.command(text)
      await settle()
    },
    async close() {
      wire.closeWindow(w.id)
      w.id = 0
      w.open = null
      await settle()
      await sync()
    },
    block: (x, y, z) => bot.stateName(w.blocks.get(posKey(at(x, y, z)))),
    window: () => (w.open ? { ...w.open, size: w.slots.length } : null),
    contents: () => ({ slots: w.slots.map((s, i) => (s ? `${i}:${s}` : null)).filter(Boolean).join(' '), cursor: w.cursor }),
  }
}

async function waitSpawn(bot) {
  for (let i = 0; i < SPAWN_LIMIT_POLLS && !bot.spawned; i++) await sleep(50)
  for (let i = 0; i < SPAWN_TICKS; i++) await bot.tick()
  bot.base = { x: Math.floor(bot.pos.x), y: Math.floor(bot.pos.y), z: Math.floor(bot.pos.z) }
  return bot
}

module.exports = { api, sleep, newWindowState, posKey, stateString, waitSpawn }
