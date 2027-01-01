'use strict'
// Armour stand cases; prints one fact line each. stand_run.sh compares vanilla and Firn. usage: stand_bot.cjs <host> <port>
const kit = require('./object_kit.cjs')

const [host, port] = process.argv.slice(2)
const w = kit.open(host, port)
const { k, Y, actor, watcher, command, set, clear, give, click, drops, heard, say } = w

const UP = 1
const DOWN = 0
const NORTH = 2
const FLOOR = Y - 1
// Wire slots of entity_equipment.
const SLOT_NAMES = ['main', 'off', 'feet', 'legs', 'chest', 'head']

const worn = new Map()
const events = []
watcher.c.on('entity_equipment', (d) => {
  const slots = worn.get(d.entityId) || {}
  for (const s of d.equipments) slots[s.slot] = s.item
  worn.set(d.entityId, slots)
})
watcher.c.on('entity_status', (d) => { if (d.entityStatus === 32) events.push(d.entityId) })

const stands = () => k.of(watcher, 'armor_stand')
const shape = (e) => e ? `${e.x},${e.y},${e.z}/y${e.yaw}` : 'none'
const gear = (e) => {
  const slots = (e && worn.get(e.eid)) || {}
  return SLOT_NAMES.map((name, i) => slots[i] && slots[i].present ? `${name}:${k.itemName(slots[i])}` : '').filter(Boolean).join(',') || 'bare'
}
const pose = (e, key) => { const r = e.meta[key]; return r ? `${r.pitch},${r.yaw},${r.roll}` : 'default' }

const spawned = async () => {
  await k.until(() => stands().length > 0, 2500)
  await k.sleep(400)
  return stands()[0]
}
const clickAt = (e, height) => actor.c.write('use_entity', { target: e.eid, mouse: 2, x: 0, y: height, z: 0, hand: 0, sneaking: false })
const dress = async (e, item, height = 1.0, count = 1) => {
  await give(item, count)
  clickAt(e, height)
  await k.sleep(700)
}
const summon = async (nbt = '') => {
  await clear()
  await command(`/summon armor_stand 2.5 ${Y} 4.5 ${nbt}`.trim())
  return spawned()
}

async function placing () {
  for (const [name, yaw] of [['south', 0], ['southwest', 40], ['east', -100]]) {
    await clear()
    k.look(actor, yaw, 45)
    await give('armor_stand')
    click(2, FLOOR, 4, UP)
    const e = await spawned()
    say('place_' + name, { stand: shape(e), sound: heard() })
  }
  await clear()
  await set(2, Y + 1, 4, 'stone')
  await give('armor_stand')
  click(2, FLOOR, 4, UP)
  await k.sleep(800)
  say('place_blocked', { stands: stands().length })
  await clear()
  await set(2, Y, 5, 'stone')
  await give('armor_stand')
  click(2, Y, 5, NORTH)
  const side = await spawned()
  say('place_side', { stand: shape(side) })
  await clear()
  await set(2, Y + 2, 4, 'stone')
  await give('armor_stand')
  click(2, Y + 2, 4, DOWN)
  await k.sleep(800)
  say('place_below', { stands: stands().length })
}

async function dressing () {
  await clear()
  await give('armor_stand')
  click(2, FLOOR, 4, UP)
  const e = await spawned()
  for (const item of ['iron_helmet', 'diamond_chestplate', 'golden_leggings', 'leather_boots']) await dress(e, item)
  say('dress', { gear: gear(e) })
  await dress(e, 'stick')
  say('no_arms', { gear: gear(e) })
  await dress(e, null, 1.7)
  say('take_head', { gear: gear(e) })
  await dress(e, null, 1.2)
  say('take_chest', { gear: gear(e) })
  await dress(e, null, 0.2)
  say('take_feet', { gear: gear(e) })
  await dress(e, 'chainmail_leggings', 1.0)
  say('swap_legs', { gear: gear(e) })
  await dress(e, 'pumpkin', 1.0, 3)
  say('pile_on_head', { gear: gear(e) })
}

async function arms () {
  const e = await summon('{ShowArms:1b}')
  await dress(e, 'diamond_sword')
  say('arms_give', { gear: gear(e), flags: e.meta[15] })
  await dress(e, 'shield')
  say('arms_shield', { gear: gear(e) })
  await dress(e, null, 1.0)
  say('arms_take', { gear: gear(e) })
}

async function tags () {
  const e = await summon('{Small:1b,NoBasePlate:1b,Rotation:[90f],Pose:{Head:[10f,20f,30f],LeftArm:[0f,0f,-90f]},ArmorItems:[{id:"minecraft:iron_boots",Count:1b},{},{},{id:"minecraft:carved_pumpkin",Count:1b}]}')
  say('summon_tags', { stand: shape(e), flags: e.meta[15], head: pose(e, 16), left: pose(e, 18), gear: gear(e) })
  const hidden = await summon('{Invisible:1b,Marker:1b}')
  await command('/tp Boater 2.5 ' + Y + ' 2.5', 300)
  await give('stick')
  k.attack(actor, hidden.eid)
  await k.sleep(800)
  say('marker', { left: hidden.alive, base: hidden.meta[0], flags: hidden.meta[15] })
}

// Dropped items by name; the order they appear in does not matter.
async function breaking () {
  await clear()
  await give('armor_stand')
  click(2, FLOOR, 4, UP)
  const e = await spawned()
  await dress(e, 'iron_helmet')
  await give('stick')
  heard()
  events.length = 0
  k.attack(actor, e.eid)
  await k.sleep(1500)
  say('one_punch', { left: e.alive, wobbles: events.length })
  k.attack(actor, e.eid)
  await k.sleep(1500)
  say('slow_punch', { left: e.alive, wobbles: events.length })
  k.attack(actor, e.eid)
  await k.sleep(100)
  k.attack(actor, e.eid)
  await k.until(() => !e.alive, 2000)
  await k.sleep(300)
  say('two_punches', { gone: !e.alive, drops: drops(), sound: heard() })
}

async function ending () {
  const e = await summon()
  await dress(e, 'iron_helmet')
  await command('/gamemode creative Boater', 400)
  k.attack(actor, e.eid)
  await k.until(() => !e.alive, 2000)
  await k.sleep(300)
  say('creative', { gone: !e.alive, drops: drops() })
  const f = await summon('{ArmorItems:[{id:"minecraft:iron_boots",Count:1b}]}')
  await command('/kill @e[type=armor_stand]', 600)
  say('kill_command', { gone: !f.alive, drops: drops() })
  const g = await summon('{ArmorItems:[{id:"minecraft:iron_boots",Count:1b}]}')
  await command(`/summon tnt 2.5 ${Y} 6.5 {Fuse:10}`)
  await k.until(() => !g.alive, 4000)
  await k.sleep(300)
  say('explosion', { gone: !g.alive, boots: drops().includes('iron_boots'), stand: drops().includes('armor_stand') })
}

async function falling () {
  await clear()
  await command(`/summon armor_stand 2.5 ${Y + 4} 4.5`)
  const e = await spawned()
  await k.sleep(2500)
  say('fall', { y: e.y })
}

async function main () {
  await w.ready()
  await placing()
  await dressing()
  await arms()
  await tags()
  await breaking()
  await ending()
  await falling()
  w.close()
}

main().catch((err) => { console.log('crash ' + err.stack); process.exit(1) })
