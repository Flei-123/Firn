'use strict'
// check_place.cjs <result.json> [<reference.json> | -] [wrong] -- sanity of one run, or a cell by cell comparison of two runs.
const fs = require('fs')

const MIN_PLACED = 0.6
const SHOWN = 40
// Chain heads start with a random age.
const RANDOM_AGE = /^(cave_vines|weeping_vines|twisting_vines|kelp)\[age=\d+/
const load = (f) => JSON.parse(fs.readFileSync(f, 'utf8'))

const normal = (state) => state.replace(RANDOM_AGE, '$1[age=*')

// Loot that is a matter of chance.
const CHANCE_DROPS = [[/leaves$/, /./], [/(grass|fern)$/, /^wheat_seeds$/], [/_vines$/, /_vines$/], [/^chorus_plant$/, /^chorus_fruit$/]]

function dropText(result) {
  const chance = CHANCE_DROPS.filter(([item]) => item.test(result.item)).map(([, drop]) => drop)
  const drops = (result.drops || []).filter((d) => !chance.some((pattern) => pattern.test(d)))
  return drops.length ? ` drops:${drops.join(',')}` : ''
}

function cellText(result) {
  const states = result ? result.states : {}
  return Object.keys(states).sort().map((k) => `${k}:${normal(states[k])}`).join(' ') + (result ? dropText(result) : '')
}

const [file, refFile, mode] = process.argv.slice(2)
const run = load(file)
let bad = 0
const fail = (text) => { bad++; console.log('  FAIL  ' + text) }

if (run.errors.length) fail('bot errors: ' + run.errors.slice(0, 3).join(' | '))
const changed = (r) => Object.keys(r.states).length > 0 || (r.drops || []).length > 0
const placed = run.results.filter(changed).length
if (!run.results.length || placed < run.results.length * MIN_PLACED) fail(`only ${placed} of ${run.results.length} cases changed blocks`)

if (refFile && refFile !== '-') {
  const ref = load(refFile)
  if (ref.results.length !== run.results.length) fail('case lists differ')
  const wrong = []
  ref.results.forEach((r, i) => {
    const got = cellText(run.results[i])
    const want = cellText(r)
    if (got !== want) wrong.push({ r, got, want })
  })
  if (wrong.length) {
    fail(`${wrong.length} of ${ref.results.length} cases differ`)
    for (const w of wrong.slice(0, SHOWN)) console.log(`    ${w.r.item}/${w.r.scene}\n      vanilla ${w.want}\n      firn    ${w.got}`)
    if (process.env.PLACE_DIFF) fs.writeFileSync(process.env.PLACE_DIFF, wrong.map((w) => `${w.r.item}/${w.r.scene}\n  V ${w.want}\n  F ${w.got}`).join('\n') + '\n')
  } else if (!bad) {
    console.log(`  ok    ${ref.results.length} cases equal (${placed} changed blocks)`)
  }
} else if (mode === 'wrong') {
  // Negative control: a falsified state must be noticed by the comparison.
  const copy = JSON.parse(JSON.stringify(run.results))
  const victim = copy.find((r) => Object.keys(r.states).length > 0)
  if (victim) victim.states[Object.keys(victim.states)[0]] = 'bedrock'
  if (copy.some((r, i) => cellText(r) !== cellText(run.results[i]))) fail('falsified state detected')
} else if (!bad) {
  console.log(`  ok    ${run.results.length} cases, ${placed} changed blocks`)
}
process.exit(bad ? 1 : 0)
