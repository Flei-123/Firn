'use strict'
const fs = require('fs')

const [aFile, bFile, wrong] = process.argv.slice(2)
const load = (f) => JSON.parse(fs.readFileSync(f, 'utf8'))
const a = load(aFile)
const b = bFile && bFile !== '-' ? load(bFile) : null
const TICK_MS = 50
const MIN_EVENTS = { spread: 80, drain: 80, slope: 4, fall: 20, source: 3, lava: 10, harden: 20, gravity: 4, powder: 30 }
let bad = 0
const fail = (m) => { console.log('  FAIL  ' + m); bad++ }
const ok = (m) => console.log('  ok    ' + m)

// phase -> cell -> [{ state, tick }], tick counted from the first change of the phase; changes of one tick count once.
function phases(r) {
  const out = {}
  const marks = [...r.marks].reverse()
  for (const e of r.events) {
    const m = marks.find((k) => k.t <= e.t)
    if (!m || /^(dirt|grass_block)/.test(e.state)) continue // covered grass dies at a random moment
    const ph = (out[m.name] ||= { t0: e.t, n: 0, cells: {} })
    const list = (ph.cells[`${e.x},${e.y},${e.z}`] ||= [])
    const tick = (e.t - ph.t0) / TICK_MS
    const last = list[list.length - 1]
    if (last && last.state === e.state) continue
    if (last && tick - last.tick < 0.5) { last.state = e.state; continue }
    list.push({ state: e.state, tick })
    ph.n++
  }
  return out
}

function compare(name, x, y) {
  const keys = new Set([...Object.keys(x.cells), ...Object.keys(y.cells)])
  let diff = 0
  let late = 0
  for (const k of keys) {
    const p = x.cells[k] || []
    const q = y.cells[k] || []
    const sp = p.map((e) => e.state).join(' -> ')
    const sq = q.map((e) => e.state).join(' -> ')
    if (sp !== sq) {
      if (diff++ < 6) fail(`${name} ${k}\n      A: ${sp}\n      B: ${sq}`)
    } else if (p.some((e, i) => Math.abs(e.tick - q[i].tick) > 2.5)) {
      if (late++ < 4) fail(`${name} timing ${k}: A ${p.map((e) => e.tick.toFixed(1))} B ${q.map((e) => e.tick.toFixed(1))}`)
    }
  }
  if (!diff && !late) ok(`${name}: ${keys.size} cells, states and timing identical`)
  else bad++
}

if (a.errors.length || a.kicked) fail('errors ' + JSON.stringify(a.errors) + ' kicked ' + a.kicked)
const pa = phases(a)
if (wrong) { const c = pa.spread.cells; const k = Object.keys(c)[3]; c[k][0].state = 'water[level=3]x' }
for (const ph of Object.keys(MIN_EVENTS)) {
  const n = pa[ph] ? pa[ph].n : 0
  if (n < MIN_EVENTS[ph]) fail(`${ph}: only ${n} changes`)
}
const ref = b ? phases(b) : wrong ? phases(a) : null
if (ref) for (const ph of Object.keys(MIN_EVENTS)) if (pa[ph] && ref[ph]) compare(ph, pa[ph], ref[ph])
process.exit(bad ? 1 : 0)
