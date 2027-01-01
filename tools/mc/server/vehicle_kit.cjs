'use strict'
// What the vehicle bots share: two clients (the actor and a watcher), what they see of entities, and waiting for state.
const path = require('path')
const root = process.env.MCBOT_MODULES || '/root/firn/tools/mcserver/node_modules'
const mc = require(path.join(root, 'minecraft-protocol'))
const data = require(path.join(root, 'minecraft-data'))('1.20.1')

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))

function connect (host, port, username) {
  const c = mc.createClient({ host, port: Number(port), username, auth: 'offline', version: '1.20.1', hideErrors: true })
  const bot = { c, eid: 0, pos: null, positions: 0, entities: new Map(), passengers: new Map(), slots: [], window: null, items: [] }
  c.on('login', (d) => { bot.eid = d.entityId })
  c.on('position', (d) => {
    // Flags mark relative values; vehicles only ever send absolute ones.
    bot.pos = { x: d.x, y: d.y, z: d.z }
    bot.positions++
    c.write('teleport_confirm', { teleportId: d.teleportId })
  })
  c.on('spawn_entity', (d) => bot.entities.set(d.entityId, { eid: d.entityId, type: data.entities[d.type].name, x: d.x, y: d.y, z: d.z, meta: {}, alive: true }))
  c.on('entity_metadata', (d) => {
    const e = bot.entities.get(d.entityId)
    if (e) for (const m of d.metadata) e.meta[m.key] = m.value
  })
  const shift = (d) => {
    const e = bot.entities.get(d.entityId)
    if (e) { e.x += d.dX / 4096; e.y += d.dY / 4096; e.z += d.dZ / 4096 }
  }
  c.on('rel_entity_move', shift)
  c.on('entity_move_look', shift)
  c.on('entity_teleport', (d) => {
    const e = bot.entities.get(d.entityId)
    if (e) { e.x = d.x; e.y = d.y; e.z = d.z }
  })
  c.on('entity_destroy', (d) => { for (const id of d.entityIds) { const e = bot.entities.get(id); if (e) e.alive = false } })
  c.on('set_passengers', (d) => bot.passengers.set(d.entityId, d.passengers))
  c.on('open_window', (d) => { bot.window = { id: d.windowId, type: d.inventoryType, items: [], state: 0 } })
  c.on('window_items', (d) => { if (bot.window && d.windowId === bot.window.id) { bot.window.items = d.items; bot.window.state = d.stateId } })
  c.on('set_slot', (d) => { if (bot.window && d.windowId === bot.window.id) { bot.window.items[d.slot] = d.item; bot.window.state = d.stateId } })
  c.on('end', (reason) => { if (!bot.leaving) { console.log('disconnected ' + username + ' ' + reason); process.exit(1) } })
  return bot
}

// Polls until `test` holds; false after the limit, so a missing behaviour becomes a fact and not a hang.
async function until (test, limit = 8000) {
  const end = Date.now() + limit
  while (!test()) {
    if (Date.now() > end) return false
    await sleep(25)
  }
  return true
}

// Living entities of a type, newest last.
const of = (bot, type) => [...bot.entities.values()].filter((e) => e.alive && e.type === type)

const look = (bot, yaw, pitch) => bot.c.write('look', { yaw, pitch, onGround: true })
const useItem = (bot) => bot.c.write('use_item', { hand: 0, sequence: 1 })
const interact = (bot, eid, sneaking) => bot.c.write('use_entity', { target: eid, mouse: 0, hand: 0, sneaking })
// Use before swing, as the real client does: the swing restarts the attack cooldown.
const attack = (bot, eid) => { bot.c.write('use_entity', { target: eid, mouse: 1, sneaking: false }); bot.c.write('arm_animation', { hand: 0 }) }
const sneak = (bot, on) => bot.c.write('entity_action', { entityId: bot.eid, actionId: on ? 0 : 1, jumpBoost: 0 })
const itemName = (slot) => slot && slot.present ? data.items[slot.itemId].name + 'x' + slot.itemCount : 'empty'

module.exports = { data, sleep, connect, until, of, look, useItem, interact, attack, sneak, itemName }
