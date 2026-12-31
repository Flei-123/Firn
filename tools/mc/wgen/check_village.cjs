// SPDX-License-Identifier: MPL-2.0
// usage: check_village.cjs <got.json> <vanilla.json> -- exit 1 on any difference in block entities, chest content or residents. Blocks are only
// counted here: two runs of the real server already differ from each other (features depend on the order chunks are generated in),
// so the gate judges them with the vanilla generator (oracle).
'use strict'
const fs = require('fs')
const path = require('path')
const data = require(path.join(process.env.MCBOT_MODULES || '/root/firn/tools/mcserver/node_modules', 'minecraft-data'))('1.20.1')

const [got, ref] = process.argv.slice(2).map((f) => JSON.parse(fs.readFileSync(f, 'utf8')))
const states = (chunk) => { const b = Buffer.from(chunk.states, 'base64'); return new Uint16Array(b.buffer, b.byteOffset, b.length / 2) }
const name = (id) => `${data.blocksByStateId[id].name}#${id - data.blocksByStateId[id].minStateId}`

let blocks = 0, built = 0, entities = 0
const pairs = new Map()
for (const [key, want] of Object.entries(ref.chunks)) {
  const a = states(got.chunks[key]), b = states(want)
  for (let i = 0; i < b.length; i++) {
    if (b[i] !== 0) built++
    if (a[i] === b[i]) continue
    blocks++
    const pair = `${name(b[i])} -> ${name(a[i])}`
    pairs.set(pair, (pairs.get(pair) || 0) + 1)
  }
  const mine = new Set(got.chunks[key].entities), theirs = new Set(want.entities)
  for (const e of theirs) if (!mine.has(e)) entities++
  for (const e of mine) if (!theirs.has(e)) entities++
}
let chests = 0
for (const [at, want] of Object.entries(ref.chests)) {
  if (JSON.stringify(got.chests[at]) === JSON.stringify(want)) continue
  chests++
  console.log(`  chest ${at}: vanilla ${JSON.stringify(want)}\n  chest ${at}: firn    ${JSON.stringify(got.chests[at])}`)
}
const filled = Object.values(ref.chests).filter((s) => s && s.some(Boolean)).length
console.log(`  compared ${Object.keys(ref.chunks).length} chunks (${built} non-air blocks), ${Object.keys(ref.chests).length} chests (${filled} filled)`)
console.log(`  differences: ${entities} block entities, ${chests} chests (${blocks} blocks differ from this vanilla run, see the oracle)`)
for (const [pair, n] of [...pairs].sort((x, y) => y[1] - x[1]).slice(0, 12)) console.log(`    ${n}x ${pair}`)
const same = ref.residents.length > 0 && JSON.stringify(got.residents) === JSON.stringify(ref.residents)
console.log(`  ${same ? 'ok   ' : 'FAIL '} residents: vanilla [${ref.residents}] firn [${got.residents}]`)
if (!filled) { console.log('  FAIL  no filled chest to compare'); process.exit(2) }
process.exit(entities + chests || !same ? 1 : 0)
