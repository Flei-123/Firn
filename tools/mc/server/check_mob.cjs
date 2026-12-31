'use strict'
// Compares the answers of two servers to bot_mob.cjs: vanilla first, Firn second. Random values (wander, wool colour, egg timer) are left out.
const fs = require('fs')
const path = require('path')
const root = process.env.MCBOT_MODULES || '/root/firn/tools/mcserver/node_modules'
const data = require(path.join(root, 'minecraft-data'))('1.20.1')

const [vanillaFile, firnFile, ...flags] = process.argv.slice(2)
const load = (f) => JSON.parse(fs.readFileSync(f, 'utf8'))
const vanilla = load(vanillaFile)
const firn = load(firnFile)
// Negative control: a falsified health value of the hit pig has to be noticed.
const falsify = flags.includes('--falsify')

const SPECIES = ['pig', 'cow', 'sheep', 'chicken', 'zombie']
const LEFT_HANDED_KEY = 15
const BABY_KEY = 16
const WOOL_KEY = 17
// The sun sets a zombie on fire after a random time, so that flag is not part of the spawn comparison.
const SHARED_FLAGS_KEY = 0
const SHEARED = 16
const FALL_SAMPLES = 8
const FALL_TOLERANCE = 0.001
let bad = 0

function ok(cond, message) {
  console.log((cond ? '  ok    ' : '  FAIL  ') + message)
  if (!cond) bad++
}

const about = (run, phase, eid, name) => (run.phases[phase] || []).filter((p) => p.name === name && p.d.entityId === eid).map((p) => p.d)

function firstMeta(run, phase, eid) {
  const out = {}
  for (const packet of about(run, phase, eid, 'entity_metadata')) {
    for (const m of packet.metadata) {
      if (m.key === LEFT_HANDED_KEY && m.value === 2) continue
      if (m.key === SHARED_FLAGS_KEY) continue
      // The colour is random and white, the default, is not sent at all.
      if (m.key === WOOL_KEY) continue
      // One zombie in twenty is born a baby.
      if (phase === 'spawn_zombie' && m.key === BABY_KEY) continue
      if (!(m.key in out)) out[m.key] = m.value
    }
  }
  return JSON.stringify(out)
}

// Heights of a falling mob, as far as position packets tell.
function heights(run, phase) {
  const eid = run[phase]
  const spawn = about(run, phase, eid, 'spawn_entity')[0]
  if (!spawn) return []
  let y = spawn.y
  const out = [y]
  for (const p of run.phases[phase]) {
    if (p.d.entityId !== eid) continue
    if (p.name === 'rel_entity_move' || p.name === 'entity_move_look') y += p.d.dY / 4096
    else if (p.name === 'entity_teleport') y = p.d.y
    else continue
    out.push(y)
    // What follows the landing is wandering.
    if (out.length >= FALL_SAMPLES || y === run.origin.y + 1) break
  }
  return out
}

ok(vanilla.errors.length === 0 && firn.errors.length === 0, 'no bot errors ' + vanilla.errors.concat(firn.errors).join(';'))

// Positions relative to the bot: vanilla picks a random spawn point.
const relative = (run, p) => JSON.stringify([p.x - run.origin.x, p.y - run.origin.y, p.z - run.origin.z])

for (const species of SPECIES) {
  const phase = 'spawn_' + species
  const v = about(vanilla, phase, vanilla[phase], 'spawn_entity')[0]
  const f = about(firn, phase, firn[phase], 'spawn_entity')[0]
  ok(v && f && v.type === f.type && f.type === data.entitiesByName[species].id, species + ': spawn egg gives the same entity type')
  if (!v || !f) continue
  const vr = relative(vanilla, v)
  const fr = relative(firn, f)
  ok(vr === fr, species + ': spawn position next to the bot firn ' + fr + ' vanilla ' + vr)
  const vm = firstMeta(vanilla, phase, vanilla[phase])
  const fm = firstMeta(firn, phase, firn[phase])
  ok(vm === fm, species + ': metadata firn ' + fm + ' vanilla ' + vm)
}

for (const species of ['pig', 'chicken']) {
  const v = heights(vanilla, 'fall_' + species)
  const f = heights(firn, 'fall_' + species)
  const same = v.length > 2 && v.length === f.length && v.every((y, i) => Math.abs(y - f[i]) <= FALL_TOLERANCE)
  ok(same, species + ': fall heights firn [' + f.map((y) => y.toFixed(3)) + '] vanilla [' + v.map((y) => y.toFixed(3)) + ']')
}

function slots(run, phase) {
  return (run.phases[phase] || []).filter((p) => p.name === 'set_slot' && p.d.item.present).map((p) => p.d.item.itemId)
}
const milk = data.itemsByName.milk_bucket.id
ok(slots(vanilla, 'milk').includes(milk) && slots(firn, 'milk').includes(milk), 'cow: bucket gives a milk bucket')

function wool(run) {
  const eid = run['spawn_sheep']
  const sheared = about(run, 'shear', eid, 'entity_metadata').some((p) => p.metadata.some((m) => m.key === WOOL_KEY && (m.value & SHEARED)))
  const item = (run.phases.shear || []).some((p) => p.name === 'spawn_entity' && p.d.type === data.entitiesByName.item.id)
  return JSON.stringify({ sheared, item })
}
ok(wool(vanilla) === wool(firn), 'sheep: shearing firn ' + wool(firn) + ' vanilla ' + wool(vanilla))

function health(run, phase) {
  const values = about(run, phase, run['spawn_pig'], 'entity_metadata').flatMap((p) => p.metadata).filter((m) => m.key === 9).map((m) => m.value)
  return values
}
const vh = health(vanilla, 'hit')
const fh = health(firn, 'hit').map((h) => (falsify ? h - 1 : h))
ok(vh.length > 0 && JSON.stringify(vh) === JSON.stringify(fh), 'pig: health after one hit firn ' + JSON.stringify(fh) + ' vanilla ' + JSON.stringify(vh))

function damage(run) {
  const eid = run['spawn_pig']
  const p = about(run, 'hit', eid, 'damage_event')[0]
  return p ? JSON.stringify([p.sourceTypeId, p.sourceCauseId > 0, p.sourceDirectId === p.sourceCauseId]) : 'none'
}
ok(damage(vanilla) === damage(firn), 'pig: damage event firn ' + damage(firn) + ' vanilla ' + damage(vanilla))

function death(run) {
  const eid = run['spawn_pig']
  const statuses = about(run, 'kill', eid, 'entity_status').map((d) => d.entityStatus).filter((s) => s === 3 || s === 60)
  const destroyed = (run.phases.kill || []).some((p) => p.name === 'entity_destroy' && p.d.entityIds.includes(eid))
  return JSON.stringify({ statuses, destroyed })
}
ok(death(vanilla) === death(firn), 'pig: death firn ' + death(firn) + ' vanilla ' + death(vanilla))

process.exit(bad === 0 ? 0 : 1)
