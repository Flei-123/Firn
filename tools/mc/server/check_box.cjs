// SPDX-License-Identifier: MPL-2.0
// check_box.cjs <result.json> [<vanilla.json>] [wrong]: compare the two runs key by key; alone it only checks sanity.
'use strict'
const fs = require('fs')
const [file, refFile, wrong] = process.argv.slice(2)
function load(path) {
  try {
    return JSON.parse(fs.readFileSync(path))
  } catch (e) {
    console.log(`  FAIL  unreadable result ${path}: ${e.message}`)
    process.exit(2)
  }
}
const got = load(file)
const ref = refFile && refFile !== '-' ? load(refFile) : null
// Negative control: a falsified observation must make the comparison fail.
if (wrong) got[Object.keys(ref).find((k) => k !== 'times' && k !== 'errors')] = 'falsified'

// A smelting recipe takes 200 server ticks (10 s); the client sees them over the network.
const TIMING = { first: 10000, second: 10000, third: 10000 }
const TOLERANCE = 0.2
let bad = 0
const fail = (name, detail) => { bad++; console.log(`  FAIL  ${name}\n${detail}`) }

if (!ref) {
  if (got.errors.length) fail('errors', '        ' + got.errors.join('; '))
  if (Object.keys(got).length < 2) fail('incomplete run', '        keys: ' + Object.keys(got).join(' '))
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
