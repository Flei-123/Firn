'use strict'
// Cart chests seen by hoppers, and what the TNT cart spares and what sets it off; prints one fact line each.
// cartcargo_run.sh compares vanilla and Firn. usage: cartcargo_bot.cjs <host> <port>
const kit = require('./object_kit.cjs')

const [host, port] = process.argv.slice(2)
const w = kit.open(host, port)
const { k, Y, actor, watcher, command, set, clear, prop, click, say } = w

const NORTH = 2
const HOPPER_SLOTS = 5
const CHEST_SLOTS = 27
const blockAt = (x, y, z) => prop(x, y, z, 'snowy')
const carts = (type) => k.of(watcher, type)

const summonCart = async (type, y) => {
  await command(`/summon ${type} 4.5 ${y} 6.5`)
  await k.until(() => carts(type).length > 0, 3000)
  await k.sleep(300)
  return carts(type)[0]
}

// Contents of an opened container as "name x count" in slot order.
const contents = async (open, size) => {
  actor.window = null
  open()
  await k.until(() => actor.window && actor.window.items.length, 3000)
  if (!actor.window) return 'shut'
  const held = actor.window.items.slice(0, size).filter((i) => i.present).map(k.itemName).join(',') || 'empty'
  actor.c.write('close_window', { windowId: actor.window.id })
  await k.sleep(300)
  return held
}

// Throws a stack straight down from above (x.5, z.5).
async function throwDown (name, count, y) {
  await command('/gamemode creative Boater')
  actor.c.write('held_item_slot', { slotId: 0 })
  actor.c.write('set_creative_slot', { slot: 36, item: { present: true, itemId: k.data.itemsByName[name].id, itemCount: count } })
  await command(`/tp Boater 4.5 ${y} 6.5`, 300)
  actor.c.write('abilities', { flags: 2 })
  k.look(actor, 0, 90)
  await k.sleep(200)
  actor.c.write('block_dig', { status: 3, location: { x: 0, y: 0, z: 0 }, face: 0, sequence: 0 })
  await k.sleep(300)
  await command(`/tp Boater 2.5 ${Y} 6.5`, 300)
  await command('/gamemode survival Boater', 300)
}

async function cargo () {
  await clear()
  await set(4, Y, 6, 'cobblestone')
  await set(4, Y + 1, 6, 'rail')
  const cart = await summonCart('chest_minecart', Y + 1.1)
  await set(4, Y + 2, 6, 'hopper')
  await throwDown('cobblestone', 5, Y + 4)
  await k.sleep(4000)
  const chest = () => k.interact(actor, cart.eid, false)
  say('feed', { cart: await contents(chest, CHEST_SLOTS) })
  await set(4, Y, 6, 'hopper')
  await k.sleep(4000)
  say('drain', { cart: await contents(chest, CHEST_SLOTS), hopper: await contents(() => click(4, Y, 6, NORTH), HOPPER_SLOTS) })
}

const LINE = [2, 3, 4, 5, 6]

async function tntLine () {
  await clear()
  for (const x of LINE) await set(x, Y - 1, 6, 'cobblestone')
  await set(4, Y - 1, 6, 'redstone_block')
  await set(4, Y - 1, 7, 'cobblestone')
  for (const x of LINE) await set(x, Y, 6, x === 4 ? 'activator_rail' : 'rail')
  const cart = await summonCart('tnt_minecart', Y + 0.1)
  await k.until(() => !cart.alive, 8000)
  await k.sleep(700)
  say('lit_blast', {
    gone: !cart.alive,
    rails: LINE.map((x) => blockAt(x, Y, 6)).join(','),
    supports: LINE.map((x) => blockAt(x, Y - 1, 6)).join(','),
    beside: blockAt(4, Y - 1, 7)
  })
}

async function fall (label, height) {
  await clear()
  await set(4, Y - 1, 6, 'cobblestone')
  const cart = await summonCart('tnt_minecart', Y + height)
  await k.sleep(2500)
  say(label, { alive: cart.alive, floor: blockAt(4, Y - 1, 6) })
}

async function main () {
  await w.ready()
  await cargo()
  await tntLine()
  await fall('high_fall', 8)
  await fall('low_fall', 2)
  w.close()
}

main().catch((err) => { console.log('crash ' + err.stack); process.exit(1) })
