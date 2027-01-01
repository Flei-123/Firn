'use strict'
// Shared judge of the group gates: every fact must be the same on both servers. `--falsify` flips the first Firn fact, which
// has to show up as a failure.
const fs = require('fs')

const [vanillaFile, firnFile, flag] = process.argv.slice(2)
const vanilla = JSON.parse(fs.readFileSync(vanillaFile, 'utf8'))
const firn = JSON.parse(fs.readFileSync(firnFile, 'utf8'))
if (flag === '--falsify') {
  const first = Object.values(firn.facts)[0] || {}
  const name = Object.keys(first)[0]
  if (name) first[name] = 'falsified'
}

let failed = false
for (const side of [vanilla, firn]) for (const e of side.errors) { console.log(`  FAIL  bot error: ${e.slice(0, 300)}`); failed = true }
for (const group of new Set([...Object.keys(vanilla.facts), ...Object.keys(firn.facts)])) {
  for (const name of Object.keys({ ...vanilla.facts[group], ...firn.facts[group] })) {
    const v = (vanilla.facts[group] || {})[name]
    const f = (firn.facts[group] || {})[name]
    const ok = v !== undefined && v === f
    console.log(`  ${ok ? 'ok  ' : 'FAIL'}  ${group} ${name}  vanilla ${v}, firn ${f}`)
    if (!ok) failed = true
  }
}
process.exit(failed || !Object.keys(firn.facts).length ? 1 : 0)
