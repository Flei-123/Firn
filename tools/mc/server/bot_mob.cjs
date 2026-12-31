'use strict'
// One creative bot: spawn eggs on flat ground, a fall from a pillar, milking, shearing, hitting and killing. Prints what the server said.
const path = require('path')
const root = process.env.MCBOT_MODULES || '/root/firn/tools/mcserver/node_modules'
const mc = require(path.join(root, 'minecraft-protocol'))
const data = require(path.join(root, 'minecraft-data'))('1.20.1')

const [host, portArg] = process.argv.slice(2)
const res = { phases: {}, errors: [] }
let phase = 'join'
let pos = null
let seq = 0
const mobs = new Map()

const c = mc.createClient({ host, port: parseInt(portArg, 10), username: 'MobBot', auth: 'offline', version: '1.20.1', hideErrors: true })
c.on('error', (e) => res.errors.push(String(e.message)))

const RECORDED = new Set(['spawn_entity', 'entity_metadata', 'entity_status', 'damage_event', 'entity_velocity', 'rel_entity_move',
  'entity_move_look', 'entity_teleport', 'entity_destroy', 'set_slot'])

c.on('packet', (d, meta) => {
  if (meta.state !== 'play') return
  if (meta.name === 'position') {
    if (!pos) pos = { x: d.x, y: d.y, z: d.z }
    c.write('teleport_confirm', { teleportId: d.teleportId })
    c.write('position_look', { x: d.x, y: d.y, z: d.z, yaw: 0, pitch: 0, onGround: true })
  }
  follow(meta.name, d)
  if (!RECORDED.has(meta.name)) return
  if (!res.phases[phase]) res.phases[phase] = []
  res.phases[phase].push({ name: meta.name, d })
})

// Last known position of every entity, so the bot can walk up to a fleeing one.
function follow(name, d) {
  if (!d) return
  if (name === 'spawn_entity' || name === 'entity_teleport') mobs.set(d.entityId, { x: d.x, y: d.y, z: d.z })
  const m = mobs.get(d.entityId)
  if (m && (name === 'rel_entity_move' || name === 'entity_move_look')) {
    m.x += d.dX / 4096
    m.y += d.dY / 4096
    m.z += d.dZ / 4096
  }
}

// Walks in steps the server does not reject as too fast.
async function walk(x, y, z) {
  for (;;) {
    const d = Math.hypot(x - pos.x, z - pos.z)
    const step = d > 6 ? 6 / d : 1
    pos = { x: pos.x + (x - pos.x) * step, y, z: pos.z + (z - pos.z) * step }
    c.write('position_look', { x: pos.x, y: pos.y, z: pos.z, yaw: 90, pitch: 0, onGround: true })
    await sleep(50)
    if (step === 1) return
  }
}

async function approach(eid) {
  const m = mobs.get(eid)
  if (m) await walk(m.x + 1, m.y, m.z)
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))

async function hold(item) {
  c.write('set_creative_slot', { slot: 36, item: { present: true, itemId: data.itemsByName[item].id, itemCount: 1 } })
  c.write('held_item_slot', { slotId: 0 })
  await sleep(150)
}

async function place(x, y, z, direction) {
  c.write('block_place', { hand: 0, location: { x, y, z }, direction, cursorX: 0.5, cursorY: 0.5, cursorZ: 0.5, insideBlock: false, sequence: ++seq })
  await sleep(150)
}

const EGG_REACH = 10

// Newest mob of a type that was announced during the current phase; one that came with a distant chunk is not from the egg.
function spawned(species) {
  const type = data.entitiesByName[species].id
  const near = (d) => Math.hypot(d.x - pos.x, d.z - pos.z) < EGG_REACH
  const hit = (res.phases[phase] || []).filter((p) => p.name === 'spawn_entity' && p.d.type === type && near(p.d)).pop()
  return hit ? hit.d.entityId : null
}

function click(target, mouse) {
  c.write('use_entity', mouse === 0 ? { target, mouse, hand: 0, sneaking: false } : { target, mouse, sneaking: false })
}

async function run() {
  while (!pos) await sleep(100)
  await sleep(2000)
  const bx = Math.floor(pos.x)
  const ground = Math.floor(pos.y) - 1
  const bz = Math.floor(pos.z)
  res.origin = { x: bx, y: ground, z: bz }

  // A pillar; an egg on its side lets the mob drop straight down.
  await hold('dirt')
  for (let i = 0; i < 4; i++) await place(bx + 3, ground + i, bz, 1)
  for (const species of ['pig', 'chicken']) {
    await hold(species + '_spawn_egg')
    phase = 'fall_' + species
    await place(bx + 3, ground + 4, bz, species === 'pig' ? 5 : 3)
    await sleep(2500)
    const id = spawned(species)
    res[phase] = id
  }

  // Animals wander off, so each one is used right after its egg.
  const start = { ...pos }
  const ids = {}
  const eggAt = async (species, z) => {
    await hold(species + '_spawn_egg')
    phase = 'spawn_' + species
    await place(bx - 2, ground, z, 1)
    await sleep(500)
    ids[species] = spawned(species)
    res[phase] = ids[species]
  }
  const useOn = async (species, item, name) => {
    await hold(item)
    phase = name
    await approach(ids[species])
    if (ids[species] !== null) click(ids[species], 0)
    await sleep(700)
  }

  await eggAt('cow', bz - 1)
  await useOn('cow', 'bucket', 'milk')
  await eggAt('sheep', bz + 1)
  await useOn('sheep', 'shears', 'shear')
  await eggAt('chicken', bz + 3)
  await eggAt('pig', bz - 3)

  // Long enough for a full swing, so that the damage does not depend on network timing.
  await hold('stick')
  await sleep(600)
  phase = 'hit'
  await approach(ids.pig)
  click(ids.pig, 1)
  await sleep(600)

  await hold('diamond_sword')
  await sleep(900)
  phase = 'kill'
  for (let i = 0; i < 3 && ids.pig !== null; i++) {
    await approach(ids.pig)
    click(ids.pig, 1)
    await sleep(900)
  }
  await sleep(1500)

  // Last, because it attacks whoever it may.
  await walk(start.x, start.y, start.z)
  await eggAt('zombie', bz + 5)

  console.log(JSON.stringify(res))
  c.end()
  setTimeout(() => process.exit(0), 300)
}

run()
setTimeout(() => { console.log(JSON.stringify(res)); process.exit(1) }, 60000)
