'use strict'
// Pistons as a client sees them: the block action of every stroke and where TNT ends up that stood in the way.
const { startBot } = require('./rs_bot_common.cjs')

const MOVE_UNIT = 4096
const ids = new Map()

// Primed TNT is the one entity both servers can place exactly that falls, rests and can be pushed.
function record(d, name, res, now) {
  res.actions = res.actions || []
  res.moves = res.moves || []
  const note = (id) => { const p = ids.get(id); if (p) res.moves.push({ t: now(), tnt: p.index, x: p.x - res.base.x, y: p.y - res.base.y, z: p.z - res.base.z }) }
  if (name === 'block_action') {
    res.actions.push({ at: `${d.location.x - res.base.x},${d.location.y - res.base.y},${d.location.z - res.base.z}`, action: d.byte1, facing: d.byte2, block: d.blockId })
  } else if (name === 'spawn_entity' && d.objectData !== undefined && !ids.has(d.entityId) && res.tntType === d.type) {
    ids.set(d.entityId, { index: ids.size, x: d.x, y: d.y, z: d.z })
    note(d.entityId)
  } else if (name === 'entity_teleport' && ids.has(d.entityId)) {
    Object.assign(ids.get(d.entityId), { x: d.x, y: d.y, z: d.z })
    note(d.entityId)
  } else if ((name === 'rel_entity_move' || name === 'entity_move_look') && ids.has(d.entityId)) {
    const p = ids.get(d.entityId)
    p.x += d.dX / MOVE_UNIT
    p.y += d.dY / MOVE_UNIT
    p.z += d.dZ / MOVE_UNIT
    note(d.entityId)
  }
}

const data = require(require('path').join(process.env.MCBOT_MODULES || '/root/firn/tools/mcserver/node_modules', 'minecraft-data'))('1.20.1')
const TNT_TYPE = data.entitiesByName.tnt.id

const set = (b, x, y, z, state) => b.command(`setblock ~${x} ~${y} ~${z} ${state}`)

// Each scene: a TNT block beside a redstone block primes (mark "tnt"), the piston is powered once it rests (mark "on") and
// read again after the stroke (mark "off"), all before the fuse of 80 ticks runs out. `/summon` would need a Fuse tag.
function scene(b, name, power, tnt, primer) {
  b.actCommand(`${name}-tnt`, `fill ~${primer[0]} ~${primer[1]} ~${primer[2]} ~${primer[0]} ~${primer[1]} ~${primer[2]} redstone_block`)
  b.actCommand(`${name}-on`, `setblock ~${power[0]} ~${power[1]} ~${power[2]} redstone_block`)
  b.actCommand(`${name}-off`, `setblock ~${power[0]} ~${power[1]} ~${power[2]} air`)
}

startBot((b) => {
  b.command('gamerule randomTickSpeed 0')
  set(b, -5, 0, 4, 'piston[facing=east]')
  set(b, 6, 0, 6, 'piston[facing=up]')
  // Above the ground: honey would otherwise stick to the floor and refuse to move.
  set(b, -5, 1, -8, 'sticky_piston[facing=east]')
  set(b, -4, 1, -8, 'honey_block')
  set(b, -4, 0, 4, 'tnt')
  set(b, -4, 2, -8, 'tnt')
  // High above the piston: a redstone block beside the cell over it would power it (quasi-connectivity).
  set(b, 6, 3, 6, 'tnt')
  scene(b, 'side', [-6, 0, 4], [-4, 0, 4], [-4, -1, 4])
  scene(b, 'up', [7, 0, 6], [6, 3, 6], [7, 3, 6])
  scene(b, 'honey', [-6, 1, -8], [-4, 2, -8], [-4, 3, -8])
}, { gap: 1300, tail: 3000, onPacket: (d, name, res, now) => { res.tntType = TNT_TYPE; record(d, name, res, now) } })
