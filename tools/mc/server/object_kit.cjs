'use strict'
// What the bots for placed things share: an actor and a watcher on a flat world, commands, block states and entity facts.
const k = require('./vehicle_kit.cjs')

const Y = -60

function open (host, port) {
  const actor = k.connect(host, port, 'Boater')
  const watcher = k.connect(host, port, 'Watcher')
  const states = new Map()
  const sounds = []
  watcher.c.on('block_change', (d) => states.set(`${d.location.x},${d.location.y},${d.location.z}`, d.type))
  watcher.c.on('multi_block_change', (d) => {
    const c = d.chunkCoordinates
    for (const r of d.records) states.set(`${c.x * 16 + ((r >> 8) & 15)},${c.y * 16 + (r & 15)},${c.z * 16 + ((r >> 4) & 15)}`, Math.floor(r / 4096))
  })
  // The spawn packet's direction and angles, which the shared entity record leaves out.
  watcher.c.on('spawn_entity', (d) => Object.assign(watcher.entities.get(d.entityId), { data: d.objectData, yaw: d.yaw, pitch: d.pitch }))
  // Neutral sounds only: frames and paintings, without the noise of pickups and mobs.
  // Without the player's own attack sounds, which no gate here is about.
  watcher.c.on('sound_effect', (d) => { if (d.soundCategory !== 'player') sounds.push(d.soundCategory + ':' + JSON.stringify(d.sound)) })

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
  const command = async (text, wait = 150) => { actor.c.chat(text); await k.sleep(wait) }
  const set = (x, y, z, block) => command(`/setblock ${x} ${y} ${z} ${block}`)
  const clear = async () => {
    await command('/kill @e[type=!player]')
    await command(`/fill -6 ${Y} 2 12 ${Y + 6} 10 air`)
    await command(`/fill -6 ${Y - 1} 2 12 ${Y - 1} 10 stone`)
    await command('/kill @e[type=!player]', 800)
    watcher.entities.forEach((e) => { e.alive = false })
    sounds.length = 0
  }
  const give = async (name, count = 1, slot = 0) => {
    await command('/gamemode creative Boater')
    const item = name ? { present: true, itemId: k.data.itemsByName[name].id, itemCount: count } : { present: false }
    actor.c.write('set_creative_slot', { slot: 36 + slot, item })
    actor.c.write('held_item_slot', { slotId: slot })
    await command('/gamemode survival Boater', 300)
  }
  // Clicks the middle of a face of a block with the held item.
  const click = (x, y, z, face) => actor.c.write('block_place', { hand: 0, location: { x, y, z }, direction: face, cursorX: 0.5, cursorY: 0.5, cursorZ: 0.5, insideBlock: false, sequence: 1 })
  // Dropped items as "name x count", sorted.
  const drops = () => k.of(watcher, 'item').map((i) => i.meta[8] ? k.itemName(i.meta[8]) : '?').sort().join(',') || 'none'
  const heard = () => sounds.splice(0).join('+') || 'none'
  const say = (name, facts) => console.log(name + ' ' + Object.entries(facts).map(([key, v]) => key + '=' + v).join(' '))
  const ready = async () => {
    await k.until(() => actor.pos && watcher.pos, 20000)
    await command('/gamerule doMobSpawning false')
    await command(`/tp Watcher 2.5 ${Y + 4} 0.5`)
    await command('/gamemode spectator Watcher')
    await command(`/tp Boater 2.5 ${Y} 2.5`, 1000)
    // A loaded server may still be sending chunks: wait until a block change comes back.
    await set(6, Y, 9, 'stone')
    await k.until(() => prop(6, Y, 9, 'snowy') === 'stone', 20000)
  }
  const close = () => { actor.leaving = watcher.leaving = true; process.exit(0) }
  return { k, Y, actor, watcher, prop, command, set, clear, give, click, drops, heard, say, ready, close }
}

module.exports = { open }
