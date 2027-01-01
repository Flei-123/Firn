// SPDX-License-Identifier: MPL-2.0
// Reduces a run of bot_ground.cjs to facts that do not depend on the dice and compares them.
//   node check_ground.cjs run.json [reference.json] [wrong]
'use strict'
const fs = require('fs')
const { MEAL, BRUSH } = require('./ground_scene.cjs')

// The cells whose final state tells whether the case worked, as offsets from the case cell.
const CELLS = {
  fern: [[0, 0, 0], [0, 1, 0]], 'short grass': [[0, 0, 0], [0, 1, 0]], petals: [[0, 0, 0]], pitcher: [[0, 0, 0]], cocoa: [[0, 0, 0]],
  'rooted dirt': [[0, 0, 0]], netherrack: [[0, 0, 0]], 'mangrove leaves': [[0, 1, 0]],
}

function facts(file) {
  const run = JSON.parse(fs.readFileSync(file, 'utf8'))
  if (run.errors.length || run.kicked) throw new Error(`${file}: ${run.errors.join('; ') || run.kicked}`)
  const out = {}
  const at = (x, y, z) => run.events.filter((e) => e.x === x && e.y === y && e.z === z).map((e) => e.state)
  for (const c of MEAL) {
    out[c.name] = CELLS[c.name].map(([dx, dy, dz]) => at(c.x + dx, dy, c.z + dz).pop() || 'unchanged').join(' ')
  }
  // Repeats are dropped: a server may resend a block it did not change.
  const dig = at(BRUSH.x, 0, BRUSH.z).filter((s, i, all) => s !== all[i - 1])
  // How far the short touch got depends on the tick it ended on; that it settles and what the long dig does must not.
  const settled = dig.lastIndexOf('suspicious_sand[dusted=0]')
  out.settles = settled > 0 ? 'yes' : 'no'
  out.brush = dig.slice(settled + 1).join(' ')
  return out
}

const [file, reference, mode] = process.argv.slice(2)
const got = facts(file)
const want = reference && reference !== '-' ? facts(reference) : { ...got }
if (mode === 'wrong') want.brush = 'sand'
let bad = 0
for (const key of Object.keys(got)) {
  const ok = got[key] === want[key] && got[key] !== 'unchanged'
  if (!ok) bad++
  console.log(`  ${ok ? 'ok  ' : 'FAIL'}  ${key}: ${got[key]}${ok ? '' : ` (expected ${want[key]})`}`)
}
process.exit(bad ? 1 : 0)
