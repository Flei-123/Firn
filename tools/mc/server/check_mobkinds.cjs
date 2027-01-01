'use strict'
// Judges the measurements of bot_mobkinds.cjs: `node check_mobkinds.cjs vanilla.json firn.json [--falsify]`.
const fs = require('fs')

const [vanillaFile, firnFile, flag] = process.argv.slice(2)
const vanilla = JSON.parse(fs.readFileSync(vanillaFile, 'utf8'))
const firn = JSON.parse(fs.readFileSync(firnFile, 'utf8'))
if (flag === '--falsify') Object.assign(firn.facts.wither_skeleton || {}, { withers: false })

const FACTS = {
  wither_skeleton: ['held', 'health', 'attacks', 'withers'],
  endermite: ['health', 'attacks'],
  zombified_piglin: ['held', 'health', 'attacksUnprovoked', 'attacksWhenHit'],
  mooshroom: ['health', 'stew', 'becameCow', 'dropped'],
}

let failed = false
for (const side of [vanilla, firn]) for (const e of side.errors) console.log(`  note  ${e.slice(0, 300)}`)
for (const [species, names] of Object.entries(FACTS)) {
  for (const name of names) {
    const v = (vanilla.facts[species] || {})[name]
    const f = (firn.facts[species] || {})[name]
    const ok = v !== undefined && v === f
    const label = name === 'withers' ? `${species} withers` : `${species} ${name}`
    console.log(`  ${ok ? 'ok  ' : 'FAIL'}  ${label}  vanilla ${v}, firn ${f}`)
    if (!ok) failed = true
  }
}
process.exit(failed ? 1 : 0)
