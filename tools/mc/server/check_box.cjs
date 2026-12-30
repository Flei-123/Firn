// SPDX-License-Identifier: MPL-2.0
// check_box.cjs <result.json> [<vanilla.json>] [wrong]: compare the two runs key by key; alone it only checks sanity.
'use strict'
const fs = require('fs')
const [file, refFile, wrong] = process.argv.slice(2)
const got = JSON.parse(fs.readFileSync(file))
const ref = refFile && refFile !== '-' ? JSON.parse(fs.readFileSync(refFile)) : null
if (wrong || refFile === '-') got.craft_take = { slots: '0:stone*99', cursor: null }

// Server ticks of a 1.20.1 recipe are 10 s; the client sees them over the network.
const TIMING = { first: 10000, second: 10000, third: 10000 }
const TOLERANCE = 0.2
let bad = 0
const fail = (name, detail) => { bad++; console.log(`  FAIL  ${name}\n${detail}`) }

if (!ref) {
  if (got.errors.length) fail('errors', '        ' + got.errors.join('; '))
  if (!got.craft_window || !got.furnace_done) fail('incomplete run', '        keys: ' + Object.keys(got).join(' '))
  if (wrong || refFile === '-') if (got.craft_take.slots === '0:stone*99') fail('wrong expectation', '        seeded mismatch')
} else {
  for (const name of Object.keys(ref)) {
    if (name === 'times') continue
    if (JSON.stringify(got[name]) !== JSON.stringify(ref[name])) fail(name, `        vanilla: ${JSON.stringify(ref[name])}\n        firn:    ${JSON.stringify(got[name])}`)
  }
  for (const [k, want] of Object.entries(TIMING)) {
    if (!ref.times) break
    const g = got.times ? got.times[k] : NaN
    console.log(`  note  furnace ${k} ingot: vanilla ${ref.times[k]} ms, firn ${g} ms`)
    if (!(Math.abs(g - ref.times[k]) <= TOLERANCE * want)) fail(`timing ${k}`, `        more than ${TOLERANCE * 100}% apart`)
  }
}
if (!bad) console.log(`  ok    ${Object.keys(ref || got).length} observations ${ref ? 'identical to vanilla' : 'recorded'}`)
process.exit(bad ? 1 : 0)
