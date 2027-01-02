'use strict'
// Item frame and painting cases; prints one fact line each. frame_run.sh compares vanilla and Firn. usage: frame_bot.cjs <host> <port>
const kit = require('./object_kit.cjs')

const [host, port] = process.argv.slice(2)
const w = kit.open(host, port)
const { k, Y, actor, watcher, command, set, clear, give, click, drops, heard, say, prop } = w

const DOWN = 0
const UP = 1
const NORTH = 2
// Longer than the 101 tick support check.
const SUPPORT_WAIT = 12000

const frames = (type = 'item_frame') => k.of(watcher, type)
const shape = (e) => e ? `${e.type}@${e.x},${e.y},${e.z}/d${e.data}/y${e.yaw}/p${e.pitch}` : 'none'
const held = (e) => e && e.meta[8] && e.meta[8].present ? k.itemName(e.meta[8]) : 'empty'
const turned = (e) => e && e.meta[9] ? e.meta[9] : 0

async function spawned (type) {
  await k.until(() => frames(type).length > 0, 2500)
  await k.sleep(200)
  return frames(type)[0]
}

// A frame on the north face of a stone block at (2, Y+1, 5).
async function hung (type = 'item_frame') {
  await clear()
  await set(2, Y + 1, 5, 'stone')
  await give(type)
  click(2, Y + 1, 5, NORTH)
  return spawned(type)
}

async function placing () {
  for (const [name, face, y] of [['wall', NORTH, Y + 1], ['floor', UP, Y], ['ceiling', DOWN, Y + 2]]) {
    await clear()
    await set(2, y, 5, 'stone')
    await give('item_frame')
    click(2, y, 5, face)
    const e = await spawned('item_frame')
    say('place_' + name, { frame: shape(e), sound: heard() })
  }
  const glow = await hung('glow_item_frame')
  say('place_glow', { frame: shape(glow), sound: heard() })
  await clear()
  await set(2, Y + 1, 5, 'oak_leaves[persistent=true]')
  await give('item_frame')
  click(2, Y + 1, 5, NORTH)
  await k.sleep(800)
  say('place_on_leaves', { frames: frames().length })
  const first = await hung()
  click(2, Y + 1, 5, NORTH)
  await k.sleep(800)
  say('place_twice', { first: !!first, frames: frames().length })
}

async function filling () {
  const e = await hung()
  await give('diamond', 3)
  heard()
  k.interact(actor, e.eid, false)
  await k.until(() => held(e) !== 'empty', 2000)
  say('fill', { item: held(e), turn: turned(e), sound: heard() })
  k.interact(actor, e.eid, false)
  await k.until(() => turned(e) === 1, 2000)
  say('turn', { turn: turned(e), sound: heard() })
  k.attack(actor, e.eid)
  await k.until(() => held(e) === 'empty', 2000)
  await k.sleep(300)
  say('take_out', { frame_left: e.alive, item: held(e), drops: drops(), sound: heard() })
  await command('/kill @e[type=item]', 300)
  k.attack(actor, e.eid)
  await k.until(() => !e.alive, 2000)
  await k.sleep(300)
  say('break_empty', { gone: !e.alive, drops: drops(), sound: heard() })
}

async function creative () {
  const e = await hung()
  await give('diamond')
  k.interact(actor, e.eid, false)
  await k.until(() => held(e) !== 'empty', 2000)
  await command('/gamemode creative Boater', 400)
  k.attack(actor, e.eid)
  await k.sleep(800)
  say('creative_first', { frame_left: e.alive, item: held(e), drops: drops() })
  k.attack(actor, e.eid)
  await k.until(() => !e.alive, 2000)
  await k.sleep(300)
  say('creative_second', { gone: !e.alive, drops: drops() })
}

async function comparator () {
  await clear()
  await set(2, Y, 5, 'stone')
  await set(2, Y, 6, 'comparator[facing=north]')
  await set(2, Y, 7, 'redstone_wire')
  await give('item_frame')
  click(2, Y, 5, NORTH)
  const e = await spawned('item_frame')
  const power = async (want) => { await k.until(() => prop(2, Y, 7, 'power') === want, 2000); return prop(2, Y, 7, 'power') }
  await k.sleep(600)
  say('signal_empty', { power: prop(2, Y, 7, 'power') })
  await give('stick', 1)
  k.interact(actor, e.eid, false)
  say('signal_item', { power: await power('1') })
  for (let i = 0; i < 3; i++) { k.interact(actor, e.eid, false); await k.sleep(150) }
  say('signal_turned', { turn: turned(e), power: await power('4') })
  for (let i = 0; i < 5; i++) { k.interact(actor, e.eid, false); await k.sleep(150) }
  say('signal_wrapped', { turn: turned(e), power: await power('1') })
  k.attack(actor, e.eid)
  say('signal_removed', { power: await power('0') })
}

async function support () {
  const e = await hung()
  await give('emerald')
  k.interact(actor, e.eid, false)
  await k.until(() => held(e) !== 'empty', 2000)
  await set(2, Y + 1, 5, 'air')
  await k.until(() => !e.alive, SUPPORT_WAIT)
  await k.sleep(300)
  say('support_gone', { gone: !e.alive, drops: drops() })
}

async function killing () {
  const e = await hung()
  await command('/kill @e[type=item_frame]', 600)
  say('kill_command', { gone: !e.alive, drops: drops() })
}

async function summoning () {
  await clear()
  await set(2, Y + 1, 5, 'stone')
  await command(`/summon item_frame 2 ${Y + 1} 4 {Facing:2b,Item:{id:"minecraft:apple",Count:1b},ItemRotation:3b}`)
  const e = await spawned('item_frame')
  say('summon_frame', { frame: shape(e), item: held(e), turn: turned(e) })
  await clear()
  await set(2, Y + 1, 5, 'stone')
  await command(`/summon item_frame 2 ${Y + 1} 4 {Facing:2b,Fixed:1b,Invisible:1b}`)
  const f = await spawned('item_frame')
  await set(2, Y + 1, 5, 'air')
  await command('/tp Boater 2.5 ' + Y + ' 2.5', 300)
  k.attack(actor, f.eid)
  await k.sleep(800)
  say('fixed', { left: f.alive, flags: f.meta[0] || 0 })
}

// The wall starts at x = 2; `at` is the clicked column, chosen so that the painting can reach to both sides of it.
async function wall (wide, high, at = 2, row = Y) {
  await clear()
  await command(`/fill 2 ${Y} 6 ${2 + wide - 1} ${Y + high - 1} 6 stone`)
  await command(`/tp Boater 2.5 ${Y} 3.5`, 300)
  await give('painting')
  click(at, row, 6, NORTH)
  return spawned('painting')
}

async function paintings () {
  // Sizes where only one or several variants fit; the random pick is reported by its group.
  const one = await wall(1, 1)
  say('painting_1x1', { painted: !!one, small: !!one && (one.meta[8] || 0) < 7, sound: heard() })
  const wide = await wall(4, 2, 4)
  say('painting_4x2', { painting: shape(wide), variant: wide ? wide.meta[8] : 'none' })
  const big = await wall(4, 4, 4, Y + 1)
  say('painting_4x4', { painting: shape(big), large: !!big && [21, 22, 23].includes(big.meta[8]) })
  k.attack(actor, big.eid)
  await k.until(() => !big.alive, 2000)
  await k.sleep(300)
  say('painting_break', { gone: !big.alive, drops: drops(), sound: heard() })
  await clear()
  await set(2, Y, 6, 'stone')
  await give('painting')
  click(2, Y, 6, UP)
  await k.sleep(600)
  say('painting_floor', { count: frames('painting').length })
  await clear()
  await command(`/fill 0 ${Y} 6 5 ${Y + 3} 6 stone`)
  await command(`/summon painting 2 ${Y + 1} 5 {variant:"minecraft:pointer",facing:2b}`)
  const p = await spawned('painting')
  say('summon_painting', { painting: shape(p), variant: p ? p.meta[8] : 'none' })
  await command(`/fill 0 ${Y + 2} 6 5 ${Y + 3} 6 air`)
  await k.until(() => !p.alive, SUPPORT_WAIT)
  await k.sleep(300)
  say('painting_support', { gone: !p.alive, drops: drops() })
}

// A bow shot from two blocks away at a frame on the wall.
async function arrow () {
  const e = await hung()
  await command(`/tp Boater 2.5 ${Y} 1.5`, 400)
  await give('arrow', 4, 1)
  await give('bow', 1, 0)
  k.look(actor, 0, 5)
  await k.sleep(300)
  k.useItem(actor)
  await k.sleep(1300)
  actor.c.write('block_dig', { status: 5, location: { x: 0, y: 0, z: 0 }, face: 0, sequence: 2 })
  await k.until(() => !e.alive, 3000)
  say('arrow', { gone: !e.alive })
}

// Both players leave until the chunk is unloaded, then come back: the frame is stored and restored.
async function reload () {
  const e = await hung()
  await give('diamond')
  k.interact(actor, e.eid, false)
  await k.until(() => held(e) !== 'empty', 2000)
  k.interact(actor, e.eid, false)
  await k.until(() => turned(e) === 1, 2000)
  await command('/tp Boater 2000 ' + (Y + 40) + ' 2000', 300)
  await command('/gamemode creative Boater')
  await command('/tp Watcher 2000 ' + (Y + 40) + ' 2000', 300)
  await k.until(() => !e.alive, 15000)
  await k.sleep(8000)
  await command(`/tp Watcher 2.5 ${Y + 4} 0.5`, 300)
  await command(`/tp Boater 2.5 ${Y} 2.5`, 300)
  await command('/gamemode survival Boater')
  const back = await spawned('item_frame')
  say('reload', { frame: shape(back), item: held(back), turn: turned(back), count: frames().length })
}

async function main () {
  await w.ready()
  await placing()
  await filling()
  await creative()
  await comparator()
  await support()
  await killing()
  await summoning()
  await paintings()
  await arrow()
  await reload()
  w.close()
}

main().catch((err) => { console.log('crash ' + err.stack); process.exit(1) })
