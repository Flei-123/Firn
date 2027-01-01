'use strict'
// The drop and swap keys, /summon boats and a dispenser with a boat; one fact line each. usage: drop_bot.cjs <host> <port>
const k = require('./vehicle_kit.cjs')

const [host, port] = process.argv.slice(2)
const actor = k.connect(host, port, 'Boater')
const watcher = k.connect(host, port, 'Watcher')
const DROP_STACK = 3
const DROP_ONE = 4
const SWAP_HANDS = 6
const OFF_HAND_SLOT = 45

const say = (name, facts) => console.log(name + ' ' + Object.entries(facts).map(([key, v]) => key + '=' + v).join(' '))
const command = async (text) => { actor.c.chat(text); await k.sleep(300) }
const items = () => k.of(watcher, 'item').map((e) => e.meta[8] ? k.itemName(e.meta[8]) : '?').sort().join(',') || 'none'
const press = (status) => actor.c.write('block_dig', { status, location: { x: 0, y: 0, z: 0 }, face: 0, sequence: 0 })
const slot = (id, item, count) => actor.c.write('set_creative_slot', { slot: id, item: item ? { present: true, itemId: k.data.itemsByName[item].id, itemCount: count } : { present: false } })

async function clear () {
  await command('/kill @e[type=!player]')
  await k.sleep(1500)
  watcher.entities.forEach((e) => { e.alive = false })
}

async function dropKey () {
  await command('/gamemode creative Boater')
  slot(36, 'cobblestone', 5)
  actor.c.write('held_item_slot', { slotId: 0 })
  await command('/gamemode survival Boater')
  k.look(actor, 0, 0)
  await k.sleep(300)
  press(DROP_ONE)
  await k.until(() => items() !== 'none')
  await k.sleep(300)
  say('drop_one', { items: items() })
  await clear()
  press(DROP_STACK)
  await k.until(() => items() !== 'none')
  await k.sleep(300)
  say('drop_stack', { items: items() })
  await clear()
}

// F trades the hands: what lay in the off hand is what the drop key throws afterwards.
async function swapKey () {
  await command('/gamemode creative Boater')
  slot(36, 'cobblestone', 5)
  slot(OFF_HAND_SLOT, 'stick', 2)
  await command('/gamemode survival Boater')
  press(SWAP_HANDS)
  await k.sleep(500)
  press(DROP_STACK)
  await k.until(() => items() !== 'none')
  await k.sleep(300)
  say('swap_hands', { items: items() })
  await clear()
}

async function summoned () {
  await command('/summon boat ~3 ~ ~ {Type:"birch",Invulnerable:1b}')
  await k.until(() => k.of(watcher, 'boat').length > 0)
  const boat = k.of(watcher, 'boat')[0]
  if (!boat) return say('summon', { spawned: false })
  await k.sleep(500)
  say('summon', { spawned: true, wood: boat.meta[11] ?? 0 })
  await clear()
}

// A dispenser looking south at a pool, loaded through its window and fired by a redstone block.
async function dispenser () {
  const x = Math.floor(actor.pos.x)
  const y = Math.floor(actor.pos.y)
  const z = Math.floor(actor.pos.z) + 2
  await command(`/setblock ${x} ${y - 1} ${z + 1} water`)
  await command(`/setblock ${x} ${y} ${z} dispenser[facing=south]`)
  await command('/gamemode creative Boater')
  slot(36, 'acacia_boat', 1)
  await k.sleep(300)
  actor.window = null
  actor.c.write('block_place', { hand: 0, location: { x, y, z }, direction: 2, cursorX: 0.5, cursorY: 0.5, cursorZ: 0, insideBlock: false, sequence: 2 })
  await k.until(() => actor.window && actor.window.items.length > 0, 4000)
  if (!actor.window) return say('dispenser', { opened: false })
  actor.c.write('window_click', { windowId: actor.window.id, stateId: actor.window.state, slot: 36, mouseButton: 0, mode: 1, changedSlots: [], cursorItem: { present: false } })
  await k.sleep(500)
  actor.c.write('close_window', { windowId: actor.window.id })
  await command(`/setblock ${x} ${y + 1} ${z} redstone_block`)
  await k.until(() => k.of(watcher, 'boat').length > 0, 4000)
  const boat = k.of(watcher, 'boat')[0]
  say('dispenser', { boat: !!boat, wood: boat ? boat.meta[11] ?? 0 : 'none', in_front: !!boat && Math.abs(boat.z - z - 1.75) < 0.6 })
}

async function main () {
  await k.until(() => actor.pos && watcher.pos, 30000)
  await k.sleep(2000)
  for (const rule of ['doMobSpawning false', 'doDaylightCycle false']) await command('/gamerule ' + rule)
  await command('/gamemode survival Boater')
  await command('/tp Watcher ' + (actor.pos.x + 4) + ' ' + actor.pos.y + ' ' + actor.pos.z)
  await clear()
  await dropKey()
  await swapKey()
  await summoned()
  await dispenser()
  process.exit(0)
}
main()
