// SPDX-License-Identifier: MPL-2.0
// Compares two border_bot dumps and reports the differing block states, grouped by (vanilla, firn) pair.
// Usage: node border_diff.cjs <vanilla.bin> <firn.bin> [max_lines]
'use strict'
const { BLOCKS, load, describe } = require('./border_dump.cjs')

const [vanillaFile, firnFile, maxLines] = process.argv.slice(2)
const vanilla = load(vanillaFile)
const firn = load(firnFile)
const pairs = new Map()
let total = 0
for (const [chunk, want] of vanilla) {
  const got = firn.get(chunk)
  if (!got) { console.log(`missing chunk ${chunk}`); process.exit(1) }
  const [cx, cz] = chunk.split(',').map(Number)
  for (let i = 0; i < BLOCKS; i++) {
    if (want[i] === got[i]) continue
    total++
    const pair = `${describe(want[i])} | ${describe(got[i])}`
    const where = `${cx * 16 + (i & 15)} ${(i >> 8) - 64} ${cz * 16 + ((i >> 4) & 15)}`
    const edge = (i & 15) === 0 || (i & 15) === 15 || ((i >> 4) & 15) === 0 || ((i >> 4) & 15) === 15
    const e = pairs.get(pair) || { n: 0, edge: 0, where }
    e.n++
    if (edge) e.edge++
    pairs.set(pair, e)
  }
}
console.log(`chunks ${vanilla.size} differing ${total}`)
for (const [pair, e] of [...pairs].sort((a, b) => b[1].n - a[1].n).slice(0, Number(maxLines || 60))) {
  console.log(`${e.n} (edge ${e.edge}) ${pair} @ ${e.where}`)
}
