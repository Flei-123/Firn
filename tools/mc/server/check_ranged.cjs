// SPDX-License-Identifier: MPL-2.0
// Judges bot_ranged.cjs: the recording of vanilla, then of Firn. Each check reads the same fact from both.
'use strict'
const fs = require('fs')

const [vanillaFile, firnFile, ...flags] = process.argv.slice(2)
const load = (f) => JSON.parse(fs.readFileSync(f, 'utf8'))
const runs = { vanilla: load(vanillaFile), firn: load(firnFile) }
const only = process.env.RANGED_ONLY ? process.env.RANGED_ONLY.split(',') : null
// Negative control: a multishot that looses one arrow has to be noticed.
if (flags.includes('--falsify') && runs.firn.facts.multishot) runs.firn.facts.multishot.arrows = 1

let bad = 0
const show = (v) => JSON.stringify(v)
const same = (a, b) => show(a) === show(b)
const all = (list, lo, hi) => Array.isArray(list) && list.length > 0 && list.every((v) => v >= lo && v <= hi)

function ok(cond, message) {
  console.log((cond ? '  ok    ' : '  FAIL  ') + message)
  if (!cond) bad++
}

const CHECKS = [
  ['plain', 'crossbow stays empty before the charge time', (f) => same(f.early, { charged: false, loaded: 0, arrowsUsed: 0 })],
  ['plain', 'crossbow loads one arrow', (f) => same(f.full, { charged: true, loaded: 1, arrowsUsed: 1 })],
  ['plain', 'loaded crossbow looses and wears by one', (f) => f.arrows === 1 && same(f.after, { charged: false, wear: 1 })],
  ['quick', 'quick charge III loads after ten ticks', (f) => !f.early.charged && f.full.charged],
  ['multishot', 'multishot loads three for one arrow', (f) => same(f.full, { charged: true, loaded: 3, arrowsUsed: 1 })],
  ['multishot', 'multishot looses three arrows', (f) => f.arrows === 3 && f.wear === 3],
  ['multishot', 'side arrows leave about ten degrees apart', (f) => f.spread.length === 3
    && all([f.spread[1] - f.spread[0], f.spread[2] - f.spread[1]], 7, 14)],
  ['piercing', 'an arrow stops in the first pig', (f) => same(f.without, [true, false])],
  ['piercing', 'piercing goes through to the second pig', (f) => same(f.with, [true, true])],
  ['thrown', 'a trident needs ten ticks of drawing', (f) => f.early === 0 && f.full === 1 && f.inHand === 0],
  ['thrown', 'the thrown trident can be picked up, worn by one', (f) => f.backInHand === 1 && f.wear === 1],
  ['thrown', 'a trident takes 8 from a pig', (f) => f.damage === 8],
  ['loyalty', 'loyalty brings the trident back', (f) => f.full === 1 && f.inHand === 0 && f.backInHand === 1],
  ['impaling', 'impaling adds to the damage against a squid', (f) => f.without === 8 && f.with === 10],
  ['channeling', 'channeling calls lightning in a thunderstorm', (f) => f.bolts === 1],
  ['riptide', 'riptide does nothing on dry land', (f) => same(f.dry, { thrown: 0, spins: 0, wear: 0 })],
  ['riptide', 'riptide spins in water and keeps the trident', (f) => same(f.wet, { thrown: 0, spins: 1, wear: 1, inHand: 1 })],
  ['stored', 'a stored trident comes back enchanted', (f) => same(f, { full: 1, backInHand: 1, impaling: 2 })],
  ['drowned', 'an armed drowned throws every two seconds', (f) => f.armed && f.throws >= 2 && all(f.gaps, 36, 90)],
]

for (const [name, run] of Object.entries(runs)) {
  ok(run.errors.length === 0, `${name}: scenario ran (${show(run.errors).slice(0, 300)})`)
  for (const [scenario, message, test] of CHECKS) {
    if (only && !only.includes(scenario)) continue
    const fact = run.facts[scenario]
    const holds = fact !== undefined && test(fact)
    ok(holds, `${name}: ${message}${holds ? '' : ' -- ' + show(fact)}`)
  }
}
process.exit(bad ? 1 : 0)
