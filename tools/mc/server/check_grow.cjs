'use strict'
// usage: check_grow.cjs <run.json> [vanilla.json|- [wrong]]
const fs = require('fs')
const { CASES, SPOT } = require('./grow_cases.cjs')

const [aFile, bFile, wrong] = process.argv.slice(2)
const load = (f) => JSON.parse(fs.readFileSync(f, 'utf8'))
const a = load(aFile)
const b = bFile && bFile !== '-' ? load(bFile) : null
let bad = 0
const fail = (m) => { console.log('  FAIL  ' + m); bad++ }

if (a.errors.length || a.kicked) fail('errors ' + JSON.stringify(a.errors) + ' kicked ' + a.kicked)

const nameOf = (state) => state.split('[')[0]

// Block names of one case when it ends.
function outcome(run, i) {
  const mark = (name) => run.marks.find((m) => m.name === name)
  const from = mark(`C${i}`)
  const to = mark(`E${i}`)
  if (!from || !to) return null
  const last = new Map()
  for (const e of run.events) if (e.t <= to.t) last.set(`${e.x},${e.y},${e.z}`, nameOf(e.state))
  return (x, y, z) => last.get(`${SPOT.x + x},${SPOT.y + y},${SPOT.z + z}`) || 'air'
}

function summary(c, block) {
  if (c.stays) return { kept: block(0, 0, 0) === c.plant }
  const seen = new Set()
  for (let y = 0; y < 32; y++) {
    for (let x = -10; x <= 11; x++) {
      for (let z = -3; z <= 12; z++) if (c.core.includes(block(x, y, z))) seen.add(block(x, y, z))
    }
  }
  const out = { grown: c.core.filter((n) => seen.has(n)).join('+') }
  if (c.base) out.base = c.plants.filter(([x, z]) => block(x, 0, z) === c.trunk).length
  return out
}

const expected = (c) => c.stays ? { kept: true } : { grown: c.core.join('+'), ...(c.base ? { base: c.base } : {}) }

CASES.forEach((c, i) => {
  const block = outcome(a, i)
  if (!block) return fail(`${c.name}: not run`)
  const got = JSON.stringify(summary(c, block))
  const reference = b && outcome(b, i)
  let want = JSON.stringify(reference ? summary(c, reference) : expected(c))
  if (wrong && c.name === 'oak') want = want.replace('oak_log', 'birch_log')
  if (got === want) console.log(`  ok    ${c.name} ${got}`)
  else fail(`${c.name}: ${got}, want ${want}`)
})
process.exit(bad ? 1 : 0)
