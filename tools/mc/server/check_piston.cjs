'use strict'
// usage: check_piston.cjs <run.json> [vanilla.json|- [wrong]]
const fs = require('fs')

const [aFile, bFile, wrong] = process.argv.slice(2)
const load = (f) => JSON.parse(fs.readFileSync(f, 'utf8'))
const a = load(aFile)
const b = bFile && bFile !== '-' ? load(bFile) : null
let bad = 0
const fail = (m) => { console.log('  FAIL  ' + m); bad++ }
const ok = (m) => console.log('  ok    ' + m)

const TOLERANCE = 0.05

if (a.errors.length || a.kicked) fail('errors ' + JSON.stringify(a.errors) + ' kicked ' + a.kicked)

// Position of the n-th TNT when the mark was set.
function at(run, n, mark) {
  const m = run.marks.find((e) => e.name === mark)
  const seen = (run.moves || []).filter((e) => e.tnt === n && m && e.t <= m.t)
  return seen.length ? seen[seen.length - 1] : null
}

// [scene, TNT index, axis, how far the piston has to carry it]
const SCENES = [['side', 0, 'x', 'absolute'], ['up', 1, 'y', 'absolute'], ['honey', 2, 'x', 'travelled']]

function reading(run, [scene, n, axis, kind]) {
  const before = at(run, n, `${scene}-on`)
  const after = at(run, n, `${scene}-off`)
  if (!before || !after) return null
  // Across the stroke the start offset is random on both servers; against a piston face only the end counts.
  return { moved: after[axis] - before[axis], end: kind === 'absolute' ? after[axis] : after[axis] - before[axis] }
}

for (const scene of SCENES) {
  const name = `${scene[0]} carries TNT`
  const got = reading(a, scene)
  if (!got) { fail(`${name}: TNT not seen`); continue }
  const want = b ? reading(b, scene) : null
  if (wrong) { if (Math.abs(got.moved) > TOLERANCE) fail(`${name}: moved ${got.moved.toFixed(2)}, the control expects it to stay`); continue }
  if (Math.abs(got.moved) < 0.5) fail(`${name}: moved only ${got.moved.toFixed(2)}`)
  else if (want && Math.abs(got.end - want.end) > TOLERANCE) fail(`${name}: ${got.end.toFixed(2)} vanilla ${want.end.toFixed(2)}`)
  else ok(`${name}: ${got.end.toFixed(2)}`)
}

const actions = (run) => (run.actions || []).map((e) => `${e.at} action=${e.action} facing=${e.facing} block=${e.block}`)
const mine = actions(a)
if (!mine.length) fail('no block action seen')
else if (b && mine.join('; ') !== actions(b).join('; ')) fail(`block actions: ${mine.join('; ')} vanilla ${actions(b).join('; ')}`)
else ok(`block actions: ${mine.join('; ')}`)
process.exit(bad ? 1 : 0)
