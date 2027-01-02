'use strict'
// Totem of undying cases (which hand, effects, status, what is used up); prints one fact line each.
// totem_run.sh compares vanilla and Firn. usage: totem_bot.cjs <host> <port>
const kit = require('./object_kit.cjs')

const [host, port] = process.argv.slice(2)
const w = kit.open(host, port)
const { k, Y, actor, watcher, command, clear, say } = w

const HOTBAR = 36
const OFFHAND = 45
const slots = new Map()
const healths = []
const effects = new Map()
const statuses = []
actor.c.on('update_health', (d) => healths.push(d.health))
actor.c.on('set_slot', (d) => { if (d.windowId === 0) slots.set(d.slot, d.item) })
actor.c.on('window_items', (d) => { if (d.windowId === 0) d.items.forEach((item, i) => slots.set(i, item)) })
actor.c.on('entity_effect', (d) => { if (d.entityId === actor.eid) effects.set(d.effectId, `${d.effectId}:${d.amplifier}:${d.duration}`) })
watcher.c.on('entity_status', (d) => { if (d.entityId === actor.eid) statuses.push(d.entityStatus) })

const put = (slot, name) => {
  const item = { present: true, itemId: k.data.itemsByName[name].id, itemCount: 1 }
  slots.set(slot, item)
  actor.c.write('set_creative_slot', { slot, item })
}

// A fresh body with an empty inventory, then the items, then survival past the spawn shield.
async function start (items) {
  await command('/kill Boater', 800)
  actor.c.write('client_command', { actionId: 0 })
  await k.sleep(1000)
  await clear()
  await command('/gamemode creative Boater')
  await command('/clear Boater', 300)
  slots.clear()
  actor.c.write('held_item_slot', { slotId: 0 })
  for (const [slot, name] of items) put(slot, name)
  await command(`/tp Boater 4.5 ${Y} 6.5`, 300)
  await command('/gamemode survival Boater', 3500)
  healths.length = 0
  statuses.length = 0
  effects.clear()
}

// Only the totems matter: rubble from the blast lands in the free slots by chance.
const held = (slot) => { const name = k.itemName(slots.get(slot)); return name.startsWith('totem') ? name : 'no_totem' }

async function hit (label, command_) {
  await command(command_, 700)
  say(label, {
    health: healths.length ? healths[0] : 'unchanged',
    totem: statuses.includes(35),
    dead: statuses.includes(3),
    effects: [...effects.values()].sort().join(',') || 'none',
    main: held(HOTBAR),
    off: held(OFFHAND)
  })
}

const BLAST = `/summon tnt 4.5 ${Y} 6.5 {Fuse:1}`

async function main () {
  await w.ready()
  const totem = 'totem_of_undying'
  await start([[OFFHAND, totem]])
  await hit('off_hand', BLAST)
  await start([[HOTBAR, totem]])
  await hit('main_hand', BLAST)
  await start([[HOTBAR, totem], [OFFHAND, totem]])
  await hit('both_hands', BLAST)
  await start([[HOTBAR + 1, totem]])
  await hit('in_hotbar', BLAST)
  await start([[OFFHAND, totem]])
  await hit('kill_command', '/kill Boater')
  w.close()
}

main().catch((err) => { console.log('crash ' + err.stack); process.exit(1) })
