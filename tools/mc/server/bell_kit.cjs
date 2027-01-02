'use strict'
// What the bell and door scenarios hear and see: bell swings and sounds, glowing entities, the state of one watched door.
const GLOW_BIT = 0x40
const BELL = (y) => ({ x: 2, y, z: 0 })

const openIn = (block, state) => (Math.floor((state - block.minStateId) / 2) % 2) === 0

function listen(bot) {
  const got = { rings: 0, resonations: 0, glowing: new Set(), door: { opened: false, open: false, gone: false, cracked: false } }
  let door = null
  const see = (pos, state) => {
    if (!door || pos.x !== door.x || pos.y !== door.y || pos.z !== door.z) return
    const ours = state >= door.block.minStateId && state <= door.block.maxStateId
    got.door.gone = got.door.gone || !ours
    got.door.open = ours && openIn(door.block, state)
    got.door.opened = got.door.opened || got.door.open
  }
  got.watchDoor = (name, x, y, z) => {
    door = { x, y, z, block: bot.data.blocksByName[name] }
    Object.assign(got.door, { opened: false, open: false, gone: false, cracked: false })
  }
  bot.client.on('block_change', (d) => see(d.location, d.type))
  bot.client.on('multi_block_change', (d) => {
    const c = d.chunkCoordinates
    for (const record of d.records) {
      const at = { x: c.x * 16 + ((record >> 8) & 15), y: c.y * 16 + (record & 15), z: c.z * 16 + ((record >> 4) & 15) }
      see(at, Math.floor(record / 4096))
    }
  })
  bot.client.on('block_break_animation', () => { got.door.cracked = true })
  bot.client.on('block_action', (d) => { if (d.blockId === bot.data.blocksByName.bell.id) got.rings++ })
  bot.client.on('sound_effect', (d) => {
    // the decoded id is the registry id, minecraft-data counts from one
    const name = bot.data.sounds[d.sound?.soundId + 1]?.name || d.sound?.data?.soundName || ''
    if (name.includes('bell.resonate')) got.resonations++
  })
  bot.client.on('entity_metadata', (d) => {
    for (const m of d.metadata) if (m.key === 0 && typeof m.value === 'number' && (m.value & GLOW_BIT)) got.glowing.add(d.entityId)
  })
  return got
}

async function click(bot, at, face, height) {
  await bot.hold(null)
  bot.client.write('block_place', { hand: 0, location: at, direction: face, cursorX: 0.5, cursorY: height, cursorZ: 0.5, insideBlock: false, sequence: 0 })
  await bot.ticks(5)
}

// Whether the bell swung in the second after `action`.
async function ringsAfter(bot, got, action) {
  const before = got.rings
  await action()
  await bot.ticks(20)
  return got.rings > before
}

module.exports = { BELL, listen, click, ringsAfter }
