'use strict'
// Judges bot_mob_populate.cjs: the recording of vanilla, then of Firn. Which chunk gets which group is chance on both sides
// (and Firn draws other numbers), so the totals have to be of one size.
const fs = require('fs')

const [vanillaFile, firnFile, ...flags] = process.argv.slice(2)
const load = (f) => JSON.parse(fs.readFileSync(f, 'utf8'))
const runs = { vanilla: load(vanillaFile), firn: load(firnFile) }
// Negative control: an empty world has to be noticed.
if (flags.includes('--falsify')) runs.firn.facts.animals = []

const RATIO = 2.5
let bad = 0

function ok(cond, message) {
  console.log((cond ? '  ok    ' : '  FAIL  ') + message)
  if (!cond) bad++
}

const tally = (list) => {
  const n = {}
  for (const a of list) n[a.species] = (n[a.species] || 0) + 1
  return JSON.stringify(n)
}

for (const [name, run] of Object.entries(runs)) {
  const animals = run.facts.animals || []
  ok(run.errors.length === 0, `${name}: no bot errors ${run.errors.join(';')}`)
  ok(animals.length > 0, `${name}: ${animals.length} animals around the spawn point ${tally(animals)}`)
}
const v = (runs.vanilla.facts.animals || []).length
const f = (runs.firn.facts.animals || []).length
ok(f >= v / RATIO && f <= v * RATIO, `firn matches vanilla: ${f} against ${v} animals`)

process.exit(bad === 0 ? 0 : 1)
