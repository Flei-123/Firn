'use strict'
// Boat and chest boat cases; prints one fact line each. boat_run.sh compares vanilla and Firn. usage: boat_bot.cjs <host> <port>
const k = require('./vehicle_kit.cjs')

const [host, port] = process.argv.slice(2)
const actor = k.connect(host, port, 'Boater')
const watcher = k.connect(host, port, 'Watcher')
const STEPS = 10
const STEP = 0.3
const SOUTH = 0
const DOWN = 45

const say = (name, facts) => console.log(name + ' ' + Object.entries(facts).map(([key, v]) => key + '=' + v).join(' '))
const command = async (text) => { actor.c.chat(text); await k.sleep(300) }
const riders = (bot, eid) => (bot.passengers.get(eid) || []).map((id) => id === actor.eid ? 'actor' : (bot.entities.get(id) || {}).type || 'other').join(',') || 'none'
const newest = (type) => k.of(watcher, type).slice(-1)[0]
const droppedItems = () => k.of(watcher, 'item').map((e) => e.meta[8] ? k.itemName(e.meta[8]) : '?').sort().join(',') || 'none'

async function clear () {
  await command('/kill @e[type=!player]')
  await k.sleep(1500)
  watcher.entities.forEach((e) => { e.alive = false })
  await give('air', 0)
}

// Through the creative slot: the one way both servers hand out an item; the bot plays survival otherwise.
async function give (name, count = 1) {
  await command('/gamemode creative Boater')
  const item = name === 'air' ? { present: false } : { present: true, itemId: k.data.itemsByName[name].id, itemCount: count }
  actor.c.write('set_creative_slot', { slot: 36, item })
  await command('/gamemode survival Boater')
}

async function place (item, type) {
  await give(item)
  actor.c.write('held_item_slot', { slotId: 0 })
  k.look(actor, SOUTH, DOWN)
  await k.sleep(300)
  const before = k.of(watcher, type).length
  k.useItem(actor)
  await k.until(() => k.of(watcher, type).length > before)
  return k.of(watcher, type).length > before ? newest(type) : null
}

async function placing () {
  const boat = await place('spruce_boat', 'boat')
  if (!boat) return say('place', { spawned: false })
  await k.sleep(500)
  say('place', { spawned: true, wood: boat.meta[11] ?? 0, ahead: Math.abs(boat.z - actor.pos.z - 1.6) < 0.6, on_ground: Math.abs(boat.y - actor.pos.y) < 0.05 })
  return boat
}

async function riding (boat) {
  const positions = actor.positions
  k.interact(actor, boat.eid, false)
  await k.until(() => riders(watcher, boat.eid) === 'actor' && riders(actor, boat.eid) === 'actor')
  await k.sleep(500)
  say('mount', { watcher: riders(watcher, boat.eid), self: riders(actor, boat.eid), moved_to_seat: actor.positions > positions })
  const from = { x: boat.x, z: boat.z }
  for (let i = 1; i <= STEPS; i++) {
    actor.c.write('steer_boat', { leftPaddle: true, rightPaddle: true })
    actor.c.write('vehicle_move', { x: from.x, y: boat.y, z: from.z + i * STEP, yaw: 0, pitch: 0 })
    await k.sleep(50)
  }
  await k.until(() => Math.abs(boat.z - from.z - STEPS * STEP) < 0.1)
  say('drive', { arrived: Math.abs(boat.z - from.z - STEPS * STEP) < 0.1, paddles: String(boat.meta[12]) + String(boat.meta[13]) })
  k.sneak(actor, true)
  await k.until(() => riders(watcher, boat.eid) === 'none' && riders(actor, boat.eid) === 'none')
  await k.sleep(300)
  k.sneak(actor, false)
  const near = Math.hypot(actor.pos.x - boat.x, actor.pos.z - boat.z) < 2.5
  say('dismount', { watcher: riders(watcher, boat.eid), self: riders(actor, boat.eid), near })
}

// The actor walks next to the boat again so the next click is in reach.
async function approach (e) {
  await command('/tp Boater ' + e.x.toFixed(2) + ' ' + actor.pos.y.toFixed(2) + ' ' + (e.z - 2).toFixed(2))
  await k.sleep(500)
}

async function breaking (boat) {
  await approach(boat)
  await give('air')
  await k.sleep(1000)
  k.attack(actor, boat.eid)
  await k.until(() => boat.meta[10] > 0)
  say('fist_hit', { shaken: boat.meta[10] > 0, direction: boat.meta[9], alive: boat.alive })
  await give('diamond_sword')
  await k.sleep(2000)
  k.attack(actor, boat.eid)
  await k.until(() => !boat.alive && k.of(watcher, 'item').length > 0)
  await k.sleep(300)
  say('sword_hit', { alive: boat.alive, drops: droppedItems() })
}

async function openChest (boat) {
  actor.window = null
  k.sneak(actor, true)
  k.interact(actor, boat.eid, true)
  await k.until(() => actor.window && actor.window.items.length > 0, 4000)
  k.sneak(actor, false)
  return actor.window
}

async function chest () {
  const boat = await place('oak_chest_boat', 'chest_boat')
  if (!boat) return say('chest_place', { spawned: false })
  await give('cobblestone', 5)
  await k.sleep(500)
  const win = await openChest(boat)
  if (!win) return say('chest_open', { opened: false })
  actor.c.write('window_click', { windowId: win.id, stateId: win.state, slot: 54, mouseButton: 0, mode: 1, changedSlots: [], cursorItem: { present: false } })
  await k.sleep(500)
  actor.c.write('close_window', { windowId: win.id })
  await k.sleep(300)
  const again = await openChest(boat)
  say('chest', { type: win.type, size: win.items.length, kept: again ? k.itemName(again.items[0]) : 'closed' })
  if (again) actor.c.write('close_window', { windowId: again.id })
  // Out of pickup range: the spilled cargo has to still be lying there when it is counted.
  await command('/tp Boater ' + boat.x.toFixed(2) + ' ' + actor.pos.y.toFixed(2) + ' ' + (boat.z - 3.5).toFixed(2))
  await give('diamond_sword')
  await k.sleep(1500)
  k.attack(actor, boat.eid)
  await k.until(() => k.of(watcher, 'item').length > 1)
  await k.sleep(300)
  say('chest_break', { alive: boat.alive, drops: droppedItems() })
}

async function passengerMob () {
  const boat = await place('oak_boat', 'boat')
  if (!boat) return say('mob', { spawned: false })
  await command('/summon pig ' + boat.x.toFixed(2) + ' ' + boat.y.toFixed(2) + ' ' + boat.z.toFixed(2))
  await k.until(() => riders(watcher, boat.eid) === 'pig')
  say('mob_boards', { riders: riders(watcher, boat.eid) })
  k.interact(actor, boat.eid, false)
  await k.until(() => riders(watcher, boat.eid) === 'pig,actor')
  say('second_seat', { riders: riders(watcher, boat.eid) })
  k.sneak(actor, true)
  await k.until(() => riders(watcher, boat.eid) === 'pig')
  k.sneak(actor, false)
}

// A viewer that arrives later learns who already sits in a boat.
async function lateViewer () {
  const late = k.connect(host, port, 'Latecomer')
  const full = () => [...late.passengers.values()].some((p) => p.length === 1)
  await k.until(full)
  say('late_viewer', { sees_riders: full() })
  late.leaving = true
  late.c.end()
}

// The only player in a boat takes it along when he leaves and finds himself in it again.
async function relog () {
  const boat = await place('oak_boat', 'boat')
  if (!boat) return say('relog', { spawned: false })
  const join = async () => {
    const rider = k.connect(host, port, 'Relogger')
    await k.until(() => rider.pos && rider.eid)
    await k.sleep(1000)
    return rider
  }
  let rider = await join()
  await command('/tp Relogger ' + boat.x.toFixed(2) + ' ' + boat.y.toFixed(2) + ' ' + (boat.z - 1.5).toFixed(2))
  await k.sleep(500)
  k.interact(rider, boat.eid, false)
  await k.until(() => (watcher.passengers.get(boat.eid) || []).includes(rider.eid))
  rider.leaving = true
  rider.c.end()
  const gone = await k.until(() => !boat.alive)
  rider = await join()
  const back = () => k.of(watcher, 'boat').find((b) => (watcher.passengers.get(b.eid) || []).includes(rider.eid))
  await k.until(() => back())
  say('relog', { boat_left: gone, back_aboard: !!back() })
  rider.leaving = true
  rider.c.end()
}

// A boat on a rising column shakes for a while and is then thrown up.
async function bubbles () {
  const x = Math.floor(actor.pos.x)
  const y = Math.floor(actor.pos.y)
  const z = Math.floor(actor.pos.z) + 3
  // Wider than the boat, or it rests on the rim and never touches the column.
  await command(`/fill ${x - 1} ${y - 2} ${z - 1} ${x + 1} ${y - 2} ${z + 1} soul_sand`)
  await command(`/fill ${x - 1} ${y - 1} ${z - 1} ${x + 1} ${y - 1} ${z + 1} bubble_column[drag=false]`)
  await command(`/summon boat ${x + 0.5} ${y} ${z + 0.5}`)
  await k.until(() => k.of(watcher, 'boat').length > 0)
  const boat = k.of(watcher, 'boat')[0]
  if (!boat) return say('bubble', { spawned: false })
  const start = boat.y
  const shaken = await k.until(() => boat.meta[14] > 0)
  const thrown = await k.until(() => boat.y > start + 0.3)
  say('bubble', { shaken, thrown })
}

async function main () {
  await k.until(() => actor.pos && watcher.pos, 30000)
  await k.sleep(2000)
  for (const rule of ['doMobSpawning false', 'doDaylightCycle false', 'doTileDrops true']) await command('/gamerule ' + rule)
  // Beside the actor: an entity around the eyes would stop him from placing a boat.
  await command('/tp Watcher ' + (actor.pos.x + 3) + ' ' + actor.pos.y + ' ' + actor.pos.z)
  await clear()
  const boat = await placing()
  if (boat) {
    await riding(boat)
    await breaking(boat)
  }
  await clear()
  await chest()
  await clear()
  await passengerMob()
  await lateViewer()
  await clear()
  await relog()
  await clear()
  await bubbles()
  process.exit(0)
}
main()
