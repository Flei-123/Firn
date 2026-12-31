'use strict'
// Judges bot_mob_populate.cjs: the recording of vanilla, then of Firn. The seed decides which animal stands where, so every
// animal of one side needs a partner of its species on the other; they may have walked a little before the bot saw them.
const fs = require('fs')

const [vanillaFile, firnFile, ...flags] = process.argv.slice(2)
const load = (f) => JSON.parse(fs.readFileSync(f, 'utf8'))
const runs = { vanilla: load(vanillaFile), firn: load(firnFile) }
// Negative control: an empty world has to be noticed.
if (flags.includes('--falsify')) runs.firn.facts.animals = []

// Blocks around the origin that both recordings cover, and how far an animal may have walked.
const REGION = 64
const WALKED = 8
// Vanilla decorates neighbouring chunks in no fixed order, so a tree at a border may block a group on one side only.
const PAIRED = 0.6
let bad = 0

function ok(cond, message) {
  console.log((cond ? '  ok    ' : '  FAIL  ') + message)
  if (!cond) bad++
}

const column = (a) => `${a.species} ${a.x.toFixed(1)}/${a.z.toFixed(1)}`
const apart = (a, b) => Math.max(Math.abs(a.x - b.x), Math.abs(a.z - b.z))

// Animals of `list` inside the region without a partner in `others`; partners at the region's edge count.
function unpaired(list, others) {
  const free = others.slice()
  return list.filter((a) => {
    if (Math.abs(a.x) > REGION || Math.abs(a.z) > REGION) return false
    const near = free.filter((b) => b.species === a.species && apart(a, b) <= WALKED).sort((p, q) => apart(a, p) - apart(a, q))[0]
    if (!near) return true
    free.splice(free.indexOf(near), 1)
    return false
  })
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
const vanilla = runs.vanilla.facts.animals || []
const firn = runs.firn.facts.animals || []
const missing = unpaired(vanilla, firn)
const extra = unpaired(firn, vanilla)
const inside = (list) => list.filter((a) => Math.abs(a.x) <= REGION && Math.abs(a.z) <= REGION).length
const total = inside(vanilla) + inside(firn)
const paired = total - missing.length - extra.length
ok(total > 0 && paired >= PAIRED * total,
  `firn matches vanilla: ${paired} of ${total} paired, missing [${missing.map(column).join(', ')}] extra [${extra.map(column).join(', ')}]`)

process.exit(bad === 0 ? 0 : 1)
