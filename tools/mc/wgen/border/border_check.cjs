// SPDX-License-Identifier: MPL-2.0
// Judges what post-processing is responsible for: bar connections and flowing fluids. The rest of a live comparison differs
// by the order in which vanilla happens to decorate neighbouring chunks, so it is not counted.
// Usage: node border_check.cjs <vanilla.bin> <firn.bin> <firn_without_postprocessing.bin>
'use strict'
const { BLOCKS, load, describe } = require('./border_dump.cjs')

// Flowing water left over with post-processing, as a share of what is missing without it.
const MAX_WATER_SHARE = 0.4

function count(vanilla, firn) {
  const out = { bars: 0, water: 0 }
  for (const [chunk, want] of vanilla) {
    const got = firn.get(chunk)
    if (!got) throw new Error(`missing chunk ${chunk}`)
    for (let i = 0; i < BLOCKS; i++) {
      if (want[i] === got[i]) continue
      const a = describe(want[i])
      const b = describe(got[i])
      if (a.startsWith('iron_bars') && b.startsWith('iron_bars')) out.bars++
      if (/^water\[level=[1-9]/.test(a) || /^water\[level=[1-9]/.test(b)) out.water++
    }
  }
  return out
}

const [vanilla, firn, raw] = process.argv.slice(2).map(load)
const on = count(vanilla, firn)
const off = count(vanilla, raw)
let failed = false
function check(ok, text) {
  console.log(`  ${ok ? 'ok  ' : 'FAIL'}  ${text}`)
  failed = failed || !ok
}
check(on.bars === 0, `iron bars connect as in vanilla (${on.bars} differ)`)
check(on.water <= off.water * MAX_WATER_SHARE, `generated water has flowed (${on.water} cells differ, ${off.water} without post-processing)`)
check(off.bars > 0 && off.water > 0, `negative control goes red (bars ${off.bars}, water ${off.water} differ)`)
process.exit(failed ? 1 : 0)
