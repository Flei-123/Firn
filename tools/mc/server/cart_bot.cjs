'use strict'
// Rail and minecart cases; prints one fact line each. cart_run.sh compares vanilla and Firn. usage: cart_bot.cjs <host> <port>
const k = require('./vehicle_kit.cjs')

const [host, port] = process.argv.slice(2)
const actor = k.connect(host, port, 'Boater')
const watcher = k.connect(host, port, 'Watcher')
const Y = -60

const states = new Map()
watcher.c.on('block_change', (d) => states.set(`${d.location.x},${d.location.y},${d.location.z}`, d.type))
watcher.c.on('multi_block_change', (d) => {
  const c = d.chunkCoordinates
  for (const r of d.records) states.set(`${c.x * 16 + ((r >> 8) & 15)},${c.y * 16 + (r & 15)},${c.z * 16 + ((r >> 4) & 15)}`, Math.floor(r / 4096))
})
const prop = (x, y, z, name) => {
  const id = states.get(`${x},${y},${z}`)
  const block = id === undefined ? null : k.data.blocksByStateId[id]
  if (!block) return '?'
  let rest = id - block.minStateId
  for (let i = block.states.length - 1; i >= 0; i--) {
    const s = block.states[i]
    const n = rest % s.num_values
    if (s.name === name) return s.type === 'bool' ? String(n === 0) : s.type === 'int' ? String(n) : s.values[n]
    rest = Math.floor(rest / s.num_values)
  }
  return block.name
}

const say = (name, facts) => console.log(name + ' ' + Object.entries(facts).map(([key, v]) => key + '=' + v).join(' '))
const command = async (text, wait = 150) => { actor.c.chat(text); await k.sleep(wait) }
const set = (x, z, block, y = Y) => command(`/setblock ${x} ${y} ${z} ${block}`)
const carts = (type) => k.of(watcher, type)
const round = (v) => (Math.round(v * 4) / 4).toFixed(2)
const where = (e) => e && e.alive ? `${round(e.x)},${round(e.y)},${round(e.z)}` : 'gone'

async function clear () {
  await command('/kill @e[type=!player]')
  await command(`/fill -3 ${Y} 2 20 ${Y + 2} 14 air`)
  await command(`/fill -3 ${Y - 1} 2 20 ${Y - 1} 14 stone`)
  await k.sleep(800)
  watcher.entities.forEach((e) => { e.alive = false })
}

async function give (name, count = 1) {
  await command('/gamemode creative Boater')
  actor.c.write('set_creative_slot', { slot: 36, item: { present: true, itemId: k.data.itemsByName[name].id, itemCount: count } })
  actor.c.write('held_item_slot', { slotId: 0 })
  await command('/gamemode survival Boater')
}

async function summon (type, x, z, nbt = '', y = Y) {
  const before = new Set(carts(type).map((e) => e.eid))
  await command(`/summon ${type} ${x} ${y + 0.0625} ${z} ${nbt}`.trim())
  await k.until(() => carts(type).some((e) => !before.has(e.eid)), 3000)
  return carts(type).find((e) => !before.has(e.eid))
}

// Until the entity has not moved for a second.
async function settled (e, limit = 15000) {
  if (!e) return
  let last = ''
  let since = Date.now()
  await k.until(() => {
    const now = `${e.x.toFixed(2)},${e.y.toFixed(2)},${e.z.toFixed(2)},${e.alive}`
    if (now !== last) { last = now; since = Date.now() }
    return Date.now() - since > 1200
  }, limit)
}

const click = (x, y, z) => actor.c.write('block_place', { hand: 0, location: { x, y, z }, direction: 1, cursorX: 0.5, cursorY: 0.1, cursorZ: 0.5, insideBlock: false, sequence: 1 })

async function power (rail) {
  await clear()
  for (let x = 0; x <= 11; x++) await set(x, 5, `${rail}[shape=east_west]`)
  await set(-1, 5, 'redstone_block')
  await k.sleep(800)
  const on = []
  for (let x = 0; x <= 11; x++) on.push(prop(x, Y, 5, 'powered') === 'true' ? 1 : 0)
  await set(-1, 5, 'air')
  await k.sleep(800)
  const off = [0, 4, 8].map((x) => prop(x, Y, 5, 'powered'))
  say(rail, { lit: on.join(''), after: off.join(',') })
}

async function placing () {
  await clear()
  await command('/tp Boater 2.5 ' + Y + ' 3.5')
  for (const item of ['minecart', 'chest_minecart', 'hopper_minecart', 'furnace_minecart', 'tnt_minecart']) {
    await clear()
    await set(2, 5, 'rail[shape=east_west]')
    await give(item)
    click(2, Y, 5)
    await k.until(() => carts(item).length > 0, 3000)
    const e = carts(item)[0]
    say('place_' + item, { at: where(e) })
  }
}

async function curve () {
  await clear()
  for (let x = 0; x <= 3; x++) await set(x, 5, 'rail[shape=east_west]')
  await set(4, 5, 'rail[shape=south_west]')
  for (let z = 6; z <= 12; z++) await set(4, z, 'rail[shape=north_south]')
  const e = await summon('minecart', 0.5, 5.5, '{Motion:[0.4d,0.0d,0.0d]}')
  await settled(e)
  say('curve', { rest: where(e) })
}

async function braking () {
  await clear()
  for (let x = 0; x <= 12; x++) await set(x, 5, x === 4 ? 'powered_rail[shape=east_west]' : 'rail[shape=east_west]')
  const e = await summon('minecart', 0.5, 5.5, '{Motion:[0.4d,0.0d,0.0d]}')
  await settled(e)
  say('brake', { rest: where(e) })
}

async function boosting () {
  await clear()
  await set(-1, 5, 'stone')
  for (let x = 0; x <= 3; x++) { await set(x, 5, 'redstone_block', Y - 1); await set(x, 5, 'powered_rail[shape=east_west]') }
  for (let x = 4; x <= 19; x++) await set(x, 5, 'rail[shape=east_west]')
  const e = await summon('minecart', 0.5, 5.5)
  await settled(e)
  say('boost', { rest: where(e) })
}

async function slope () {
  await clear()
  await set(0, 5, 'stone')
  await set(0, 5, 'rail[shape=east_west]', Y + 1)
  await set(1, 5, 'rail[shape=ascending_west]')
  for (let x = 2; x <= 19; x++) await set(x, 5, 'rail[shape=east_west]')
  const e = await summon('minecart', 1.5, 5.5, '', Y + 1)
  await settled(e)
  say('slope', { rest: where(e) })
}

async function detector () {
  await clear()
  await set(2, 5, 'detector_rail[shape=east_west]')
  await set(2, 6, 'redstone_wire')
  await k.sleep(500)
  const e = await summon('minecart', 2.5, 5.5)
  await k.sleep(1500)
  const on = { rail: prop(2, Y, 5, 'powered'), wire: prop(2, Y, 6, 'power') }
  await command('/kill @e[type=minecart]')
  await k.sleep(2000)
  say('detector', { spawned: !!e, ...on, after: prop(2, Y, 5, 'powered'), wire_after: prop(2, Y, 6, 'power') })
}

async function ridingCase () {
  await clear()
  for (let x = 0; x <= 19; x++) await set(x, 5, 'rail[shape=east_west]')
  const e = await summon('minecart', 2.5, 5.5)
  await command('/tp Boater 2.5 ' + Y + ' 3.5', 400)
  actor.c.write('held_item_slot', { slotId: 1 })
  k.interact(actor, e.eid, false)
  const riders = () => (watcher.passengers.get(e.eid) || []).length
  await k.until(() => riders() === 1, 3000)
  const on = riders()
  k.sneak(actor, true)
  await k.until(() => riders() === 0, 3000)
  k.sneak(actor, false)
  say('ride', { mounted: on, left: riders() === 0 })
  await command('/summon pig 4.5 ' + Y + ' 5.5 {NoAI:1b}', 500)
}

async function activator () {
  await clear()
  await set(2, 4, 'redstone_block')
  await set(2, 5, 'activator_rail[shape=east_west]')
  const e = await summon('tnt_minecart', 2.5, 5.5)
  await k.sleep(1500)
  const early = e && e.alive
  await k.until(() => e && !e.alive, 8000)
  say('activator_tnt', { burns: early, exploded: !!e && !e.alive })
}

async function hopper () {
  await clear()
  await set(2, 5, 'rail[shape=east_west]')
  const e = await summon('hopper_minecart', 2.5, 5.5)
  await command('/tp Boater 2.5 ' + Y + ' 4.5', 400)
  await give('diamond', 3)
  k.look(actor, 0, 65)
  await k.sleep(300)
  actor.c.write('block_dig', { status: 3, location: { x: 0, y: 0, z: 0 }, face: 0, sequence: 1 })
  await k.sleep(2500)
  await command('/tp Boater 2.5 ' + Y + ' 3.5', 400)
  actor.window = null
  actor.c.write('held_item_slot', { slotId: 1 })
  k.interact(actor, e.eid, false)
  await k.until(() => actor.window && actor.window.items.length > 0, 3000)
  say('hopper', { first: actor.window ? k.itemName(actor.window.items[0]) : 'nowindow', left: carts('item').length })
  if (actor.window) actor.c.write('close_window', { windowId: actor.window.id })
}

async function furnace () {
  await clear()
  for (let x = 0; x <= 19; x++) await set(x, 5, 'rail[shape=east_west]')
  const e = await summon('furnace_minecart', 2.5, 5.5)
  await command('/tp Boater 1.0 ' + Y + ' 5.5', 500)
  await give('coal')
  k.interact(actor, e.eid, false)
  await k.until(() => e.x > 8, 10000)
  say('furnace', { drives: e.x > 8, lit: e.meta[14] === true })
}

async function breaking (mode, weapon) {
  await clear()
  await set(2, 5, 'rail[shape=east_west]')
  const e = await summon('chest_minecart', 2.5, 5.5)
  await command('/tp Boater 2.5 ' + Y + ' 2.8', 500)
  await give(weapon)
  await command(`/gamemode ${mode} Boater`, 1200)
  k.attack(actor, e.eid)
  await k.until(() => !e.alive, 3000)
  await k.sleep(300)
  const drops = carts('item').map((i) => i.meta[8] ? k.itemName(i.meta[8]) : '?').sort().join(',') || 'none'
  say('break_' + mode, { gone: !e.alive, drops })
}

async function main () {
  await k.until(() => actor.pos && watcher.pos, 20000)
  await command('/gamerule doMobSpawning false')
  await command('/tp Watcher 6.5 ' + (Y + 3) + ' 9.5')
  await command('/gamemode spectator Watcher')
  await command('/tp Boater 2.5 ' + Y + ' 1.5', 1000)
  await power('powered_rail')
  await power('activator_rail')
  await placing()
  await curve()
  await braking()
  await boosting()
  await slope()
  await detector()
  await ridingCase()
  await activator()
  await hopper()
  await furnace()
  await breaking('creative', 'stick')
  await breaking('survival', 'diamond_sword')
  actor.leaving = watcher.leaving = true
  process.exit(0)
}

main().catch((err) => { console.log('crash ' + err.stack); process.exit(1) })
