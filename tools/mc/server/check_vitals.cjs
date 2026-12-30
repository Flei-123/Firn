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
    const list = (out[k] = out[k] || [])
    // A repeated experience bar carries no news; vanilla resends it on some ticks.
    if (k !== 'xp' || JSON.stringify(list[list.length - 1]) !== JSON.stringify(v)) list.push(v)
  }
  if (out.air) out.air = [{ air: Math.min(...out.air.map((a) => a.air)) }, out.air[out.air.length - 1]]
  return out
}

// A downward speed without a push is the server's own gravity, which depends on how many ticks ran since the last movement packet.
const gravityOnly = (v) => v.x === 0 && v.z === 0 && v.y <= 0

function same(a, b, kind) {
  if (kind === 'velocity' && gravityOnly(a) && gravityOnly(b)) return true
  return Object.keys({ ...a, ...b }).every((key) => {
    if (typeof a[key] === 'number' && typeof b[key] === 'number') return Math.abs(a[key] - b[key]) <= (TOLERANCE[key] || 0)
    return a[key] === b[key]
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
