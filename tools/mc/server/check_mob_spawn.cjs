'use strict'
// Judges bot_mob_spawn.cjs: the recording of vanilla, then of Firn.
const fs = require('fs')

const [vanillaFile, firnFile, ...flags] = process.argv.slice(2)
const load = (f) => JSON.parse(fs.readFileSync(f, 'utf8'))
const runs = { vanilla: load(vanillaFile), firn: load(firnFile) }
// Negative control: a monster born in the light has to be noticed.
if (flags.includes('--falsify')) runs.firn.facts.lit.push({ species: 'zombie', distance: 40, inside: true })

// Vanilla keeps 24 blocks around a player free; the client sees a position a few ticks old at worst.
const CLEARANCE = 23
let bad = 0

function ok(cond, message) {
  console.log((cond ? '  ok    ' : '  FAIL  ') + message)
  if (!cond) bad++
}

const tally = (list) => {
  const n = {}
  for (const b of list) n[b.species] = (n[b.species] || 0) + 1
  return JSON.stringify(n)
}
const closest = (list) => list.reduce((m, b) => Math.min(m, b.distance), Infinity)

for (const [name, run] of Object.entries(runs)) {
  const f = run.facts
  ok(run.errors.length === 0, `${name}: no bot errors ${run.errors.join(';')}`)
  if (!f.noon || !f.lit || !f.peaceful || !f.animals || !f.walkAway) {
    ok(false, `${name}: all measurements taken`)
    continue
  }
  ok(f.noon.length === 0, `${name}: no monsters on a sunny field ${tally(f.noon)}`)
  ok(f.night.length > 0, `${name}: monsters at night ${tally(f.night)}`)
  ok(f.night.some((b) => b.species === 'zombie'), `${name}: zombies among them`)
  ok(closest(f.night) >= CLEARANCE, `${name}: none near the player, closest ${closest(f.night).toFixed(1)}`)
  const inside = f.lit.filter((b) => b.inside)
  ok(inside.length === 0, `${name}: none born on lit ground ${tally(inside)}`)
  ok(f.lit.length > inside.length, `${name}: still some in the dark around it ${tally(f.lit)}`)
  ok(f.peaceful.before > 0 && f.peaceful.after === 0 && f.peaceful.born === 0,
    `${name}: peaceful removes monsters (${f.peaceful.before} -> ${f.peaceful.after}, ${f.peaceful.born} new)`)
  ok(f.gameruleOff === 0, `${name}: doMobSpawning false spawns nothing (${f.gameruleOff})`)
  ok(f.animals.length > 0, `${name}: animals by day ${tally(f.animals)}`)
  ok(closest(f.animals) >= CLEARANCE, `${name}: none near the player, closest ${closest(f.animals).toFixed(1)}`)
  const w = f.walkAway
  ok(!w.far && w.near && w.cow, `${name}: 150 blocks away the zombie goes, at 105 it stays, the cow stays (${JSON.stringify(w)})`)
}

process.exit(bad === 0 ? 0 : 1)
