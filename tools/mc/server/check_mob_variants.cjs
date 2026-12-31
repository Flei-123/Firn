'use strict'
// Judges bot_mob_variants.cjs: the recording of vanilla, then of Firn.
const fs = require('fs')

const [vanillaFile, firnFile, ...flags] = process.argv.slice(2)
const load = (f) => JSON.parse(fs.readFileSync(f, 'utf8'))
const runs = { vanilla: load(vanillaFile), firn: load(firnFile) }
// Negative control: a husk catching fire has to be noticed.
if (flags.includes('--falsify')) runs.firn.facts.burns.husk = true

let bad = 0

function ok(cond, message) {
  console.log((cond ? '  ok    ' : '  FAIL  ') + message)
  if (!cond) bad++
}

for (const [name, run] of Object.entries(runs)) {
  const f = run.facts
  ok(run.errors.length === 0, `${name}: no bot errors ${run.errors.join(';')}`)
  if (!f.burns || f.slowness === undefined) {
    ok(false, `${name}: all measurements taken`)
    continue
  }
  ok(f.burns.zombie && f.burns.skeleton, `${name}: zombie and skeleton burn at noon ${JSON.stringify(f.burns)}`)
  ok(!f.burns.husk, `${name}: the husk does not burn`)
  ok(f.burns.stray, `${name}: the stray burns`)
  ok(f.hunger === 140, `${name}: a husk's hit makes hungry (${f.hunger})`)
  ok(f.zombieHunger === null, `${name}: a zombie's does not (${f.zombieHunger})`)
  ok(f.slowness === 600, `${name}: a stray's arrow slows (${f.slowness})`)
}

process.exit(bad === 0 ? 0 : 1)
