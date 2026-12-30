'use strict'
// One creative player of the "place" gate: connects, walks, plays the clicks of a case and remembers the block states it saw.
const path = require('path')
const root = process.env.MCBOT_MODULES || '/root/firn/tools/mcserver/node_modules'
const mc = require(path.join(root, 'minecraft-protocol'))
const data = require(path.join(root, 'minecraft-data'))('1.20.1')
const { describe } = require('./rs_bot_common.cjs')

// A loaded server can take seconds per tick.
const SYNC_TIMEOUT_MS = 120000
const MAX_HOP = 8
const ITEM_ENTITY = data.entitiesByName.item.id
// Metadata index of the stack an item entity carries.
const ITEM_STACK_KEY = 8

class PlaceBot {
  constructor(host, port, username, errors) {
    this.errors = errors
    this.world = new Map()
    this.drops = new Map()
    this.here = null
    this.seq = 0
    this.eid = 0
    this.waiting = null
    this.client = mc.createClient({ host, port, username, auth: 'offline', version: '1.20.1', hideErrors: true })
    // Resolves with the spawn position.
    this.joined = new Promise((resolve) => { this.onJoin = resolve })
    this.client.on('error', (e) => errors.push(String(e.message)))
    this.client.on('kick_disconnect', (p) => errors.push('kicked ' + p.reason))
    this.client.on('packet', (d, meta) => this.receive(d, meta.name))
  }

  receive(d, name) {
    if (name === 'login') this.eid = d.entityId
    else if (name === 'position') this.teleported(d)
    else if (name === 'acknowledge_player_digging') { if (this.waiting && d.sequenceId >= this.waiting.seq) this.waiting.done() }
    // Only the first sighting counts: an item seen again later has slid away from where it dropped.
    else if (name === 'spawn_entity' && d.type === ITEM_ENTITY && !this.drops.has(d.entityId)) this.drops.set(d.entityId, { x: d.x, z: d.z, item: null })
    else if (name === 'entity_metadata') this.stackSeen(d)
    else if (name === 'block_change') this.record(d.location.x, d.location.y, d.location.z, d.type)
    else if (name === 'multi_block_change') this.recordSection(d)
  }

  teleported(d) {
    this.client.write('teleport_confirm', { teleportId: d.teleportId })
    this.client.write('position_look', { x: d.x, y: d.y, z: d.z, yaw: 0, pitch: 0, onGround: false })
    if (this.here) return
    this.here = { x: d.x, y: d.y, z: d.z }
    this.client.write('abilities', { flags: 2 })
    this.onJoin(this.here)
  }

  stackSeen(d) {
    const drop = this.drops.get(d.entityId)
    if (!drop) return
    const stack = d.metadata.find((m) => m.key === ITEM_STACK_KEY)
    if (stack && stack.value.itemId !== undefined) drop.item = data.items[stack.value.itemId].name
  }

  record(x, y, z, state) { this.world.set(`${x},${y},${z}`, describe(state)) }

  recordSection(d) {
    const c = d.chunkCoordinates
    for (const r of d.records) {
      const v = BigInt(r)
      const pos = Number(v & 0xfffn)
      this.record(c.x * 16 + ((pos >> 8) & 15), c.y * 16 + (pos & 15), c.z * 16 + ((pos >> 4) & 15), Number(v >> 12n))
    }
  }

  // One server tick, however slow the server is: a harmless "stop digging" is acknowledged by the next tick, and the player
  // ticks (which turns the head towards the last rotation) right after that acknowledgement.
  tick() {
    return new Promise((resolve) => {
      const timer = setTimeout(() => { this.errors.push('no acknowledgement from the server'); resolve() }, SYNC_TIMEOUT_MS)
      this.waiting = { seq: ++this.seq, done: () => { clearTimeout(timer); this.waiting = null; resolve() } }
      const location = { x: Math.floor(this.here.x), y: Math.floor(this.here.y), z: Math.floor(this.here.z) }
      this.client.write('block_dig', { status: 1, location, face: 1, sequence: this.seq })
    })
  }

  hold(slot, name) {
    this.client.write('set_creative_slot', { slot: 36 + slot, item: { present: true, itemId: data.itemsByName[name].id, itemCount: 1, nbtData: undefined } })
    this.client.write('held_item_slot', { slotId: slot })
  }

  // Vanilla reads the look direction from the head yaw, which follows the rotation packet one server tick later.
  async turn(yaw, pitch) {
    this.client.write('position_look', { ...this.here, yaw, pitch, onGround: false })
    await this.tick()
  }

  // `at` is the clicked or dug block in world coordinates.
  async play(step, at) {
    if (step.kind === 'click') {
      this.hold(step.item === 'stone' ? 1 : 0, step.item)
      await this.turn(step.yaw, step.pitch)
      const [cursorX, cursorY, cursorZ] = step.cursor
      this.client.write('block_place', { hand: 0, location: at, direction: step.face, cursorX, cursorY, cursorZ, insideBlock: false, sequence: ++this.seq })
    } else if (step.kind === 'dig') {
      this.client.write('block_dig', { status: 0, location: at, face: 1, sequence: ++this.seq })
    } else if (step.kind === 'pour') {
      this.hold(2, step.item)
      await this.turn(0, 90)
      this.client.write('use_item', { hand: 0, sequence: ++this.seq })
    } else if (step.kind === 'wait') {
      for (let i = 0; i < step.ticks; i++) await this.tick()
    } else {
      this.client.write('entity_action', { entityId: this.eid, actionId: step.on ? 0 : 1, jumpBoost: 0 })
    }
  }

  async walkTo(x, y, z) {
    const from = { ...this.here }
    const hops = Math.max(1, Math.ceil(Math.hypot(x - from.x, y - from.y, z - from.z) / MAX_HOP))
    for (let i = 1; i <= hops; i++) {
      this.here = { x: from.x + (x - from.x) * i / hops, y: from.y + (y - from.y) * i / hops, z: from.z + (z - from.z) * i / hops }
      this.client.write('position', { ...this.here, onGround: false })
      await this.tick()
    }
  }

  end() { this.client.end('bye') }
}

module.exports = { PlaceBot }
