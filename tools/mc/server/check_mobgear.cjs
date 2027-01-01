'use strict'
// Judges the measurements of bot_mobgear.cjs: `node check_mobgear.cjs vanilla.json firn.json [--falsify]`.
const fs = require('fs')

const [vanillaFile, firnFile, flag] = process.argv.slice(2)
const vanilla = JSON.parse(fs.readFileSync(vanillaFile, 'utf8'))
const firn = JSON.parse(fs.readFileSync(firnFile, 'utf8'))
if (flag === '--falsify') Object.assign(firn.facts.zombie || {}, { armored: 0, boots: 0 })

let failed = false
function check(name, ok, detail) {
  console.log(`  ${ok ? 'ok  ' : 'FAIL'}  ${name}  ${detail}`)
  if (!ok) failed = true
}

// Both are random samples: four standard deviations of the difference, and never tighter than a few mobs.
function alike(name, a, na, b, nb) {
  const p = (a + b) / (na + nb)
  const spread = 4 * Math.sqrt(p * (1 - p) * (1 / na + 1 / nb))
  const ok = Math.abs(a / na - b / nb) <= Math.max(spread, 3 / Math.min(na, nb))
  check(name, ok, `vanilla ${a}/${na}, firn ${b}/${nb}`)
}

for (const side of [vanilla, firn]) for (const e of side.errors) console.log(`  note  ${e.slice(0, 300)}`)
for (const species of ['zombie', 'skeleton']) {
  const v = vanilla.facts[species]
  const f = firn.facts[species]
  if (!v || !f) { check(`${species} census`, false, 'missing'); continue }
  alike(`${species}s in armor`, v.armored, v.total, f.armored, f.total)
  alike(`${species}s with boots`, v.boots, v.total, f.boots, f.total)
  alike(`${species}s with a sword`, v.sword, v.total, f.sword, f.total)
  alike(`${species}s with a shovel`, v.shovel, v.total, f.shovel, f.total)
  alike(`${species}s with a bow`, v.bow, v.total, f.bow, f.total)
}
check('vanilla wears armor at all', (vanilla.facts.zombie || {}).armored > 0, JSON.stringify(vanilla.facts.zombie))
for (const key of ['picked', 'dropped']) {
  const v = (vanilla.facts.pickup || {})[key]
  const f = (firn.facts.pickup || {})[key]
  check(`a zombie ${key} a diamond sword`, v === true && f === true, `vanilla ${v}, firn ${f}`)
}
process.exit(failed ? 1 : 0)
