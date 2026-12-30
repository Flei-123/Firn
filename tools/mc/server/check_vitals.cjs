'use strict'
// Usage: check_vitals.cjs <got.json> [<reference.json> [wrong]]. Without a reference the run is only summarised; `wrong` skews the
// reference and has to fail.
const fs = require('fs')

const TOLERANCE = { health: 0.001, saturation: 0.001, bar: 0.001, yaw: 1, x: 2, y: 2, z: 2, air: 6, duration: 4, t: Infinity }

const load = (file) => JSON.parse(fs.readFileSync(file, 'utf8'))

// Events of one kind keep their order; the order between kinds depends on where inside a tick a server sends them.
function byKind(section) {
  const out = {}
  for (const { k, t, ...v } of section.events) {
    // An empty experience bar carries no news; vanilla resends it on some ticks.
    if (k === 'xp' && v.level === 0 && v.total === 0) continue
    ;(out[k] = out[k] || []).push(v)
  }
  // A bar resent unchanged carries no news either.
  if (out.xp) out.xp = out.xp.filter((v, i) => i === 0 || JSON.stringify(v) !== JSON.stringify(out.xp[i - 1]))
  // Weather fades over 100 ticks; where each level ends up is what counts.
  if (out.state) out.state = out.state.filter((v, i) => (v.reason !== 7 && v.reason !== 8) || !out.state.slice(i + 1).some((w) => w.reason === v.reason))
  // Freeze hits fall on every 40th tick of the server, so one or two fit into the wait; the first one is what counts.
  if (section.name === 'powder snow') for (const kind of ['damage', 'velocity', 'health']) if (out[kind]) out[kind].length = 1
  // Vanilla keeps effects in a hash map: several ending at once do so in any order.
  if (out.effectEnd) out.effectEnd.sort((a, b) => a.id - b.id)
  // Orbs appear in any order; only their values matter.
  if (out.orb) out.orb.sort((a, b) => a.value - b.value)
  // Collecting happens in whatever order the orbs arrive; the end state counts.
  if (section.name === 'collect' && out.xp) out.xp = [out.xp[out.xp.length - 1]]
  // How far cracks got depends on tick phases; where they started and ended does not.
  if (out.crack) out.crack = [out.crack[0], { stage: out.crack[out.crack.length - 1].stage < 0 ? -1 : 'growing' }]
  // TNT lit by a block hops in a random direction: that it hurts counts, not by how much.
  if (section.name.startsWith('lit ')) {
    delete out.health
    delete out.velocity
  }
  // How far the lungs have refilled by the end depends on the ticks a server ran: how low they got and that they recover count.
  if (out.air) {
    const low = Math.min(...out.air.map((a) => a.air))
    out.air = [{ air: low }, { refilled: out.air[out.air.length - 1].air > low }]
  }
  return out
}

// A downward speed without a push is the server's own gravity, which depends on how many ticks ran since the last movement packet.
const gravityOnly = (v) => v.x === 0 && v.z === 0 && v.y <= 0

function same(a, b, kind) {
  if (kind === 'velocity' && gravityOnly(a) && gravityOnly(b)) return true
  return Object.keys({ ...a, ...b }).every((key) => {
    if (typeof a[key] === 'number' && typeof b[key] === 'number') return Math.abs(a[key] - b[key]) <= (TOLERANCE[key] || 0)
    return JSON.stringify(a[key]) === JSON.stringify(b[key])
  })
}

function compareKind(label, got = [], want = []) {
  const equal = got.length === want.length && got.every((v, i) => same(v, want[i], label.split('/')[1]))
  if (equal) return console.log(`  ok    ${label}: ${got.length}`), true
  console.log(`  FAIL  ${label}\n        got  ${JSON.stringify(got).slice(0, 400)}\n        want ${JSON.stringify(want).slice(0, 400)}`)
  return false
}

function skew(run) {
  for (const s of run.sections) for (const e of s.events) if (e.k === 'health') e.health += 1
  return run
}

const [gotFile, wantFile, wrong] = process.argv.slice(2)
const got = load(gotFile)
let ok = !got.kicked && got.errors.length === 0 && got.sections.length > 0
if (!ok) console.log(`  FAIL  run: kicked=${got.kicked} errors=${JSON.stringify(got.errors).slice(0, 300)} sections=${got.sections.length}`)
if (!wantFile || wantFile === '-') {
  for (const s of got.sections) console.log(`  ${s.name}: ${Object.entries(byKind(s)).map(([k, v]) => `${k}=${v.length}`).join(' ')}`)
  process.exit(ok ? 0 : 1)
}
const want = wrong === 'wrong' ? skew(load(wantFile)) : load(wantFile)
const skip = new Set((process.env.VITALS_SKIP || '').split(',').filter(Boolean))
// Both runs follow the same script, so sections pair by position.
for (const [index, section] of want.sections.entries()) {
  const mine = got.sections[index] || { events: [] }
  const a = byKind(mine)
  const b = byKind(section)
  for (const kind of Object.keys({ ...a, ...b })) {
    if (!skip.has(kind) && !compareKind(`${index}:${section.name}/${kind}`, a[kind], b[kind])) ok = false
  }
}
process.exit(ok ? 0 : 1)
