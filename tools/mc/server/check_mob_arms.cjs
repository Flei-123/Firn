'use strict'
// Judges bot_mob_arms.cjs: the recording of vanilla, then of Firn. Random values are compared as ranges.
const fs = require('fs')

const [vanillaFile, firnFile, ...flags] = process.argv.slice(2)
const load = (f) => JSON.parse(fs.readFileSync(f, 'utf8'))
const runs = { vanilla: load(vanillaFile), firn: load(firnFile) }
// Negative control: a creeper that leaves no crater has to be noticed.
if (flags.includes('--falsify')) runs.firn.facts.blast.blocks = 0

let bad = 0

function ok(cond, message) {
  console.log((cond ? '  ok    ' : '  FAIL  ') + message)
  if (!cond) bad++
}

const between = (v, lo, hi) => v >= lo && v <= hi
const all = (list, lo, hi) => Array.isArray(list) && list.length > 0 && list.every((v) => between(v, lo, hi))
const show = (v) => JSON.stringify(v)

const CHECKS = [
  // Full draw: 6 plus up to 4 for the critical hit.
  ['full draw takes 6 to 10', 'full', (f) => all(f.full, 6, 10)],
  // How long the server saw the bow drawn depends on packet timing, so only the order against a full draw is fixed.
  ['short draw hurts, less than a full one', 'half', (f) => all(f.half, 1, 5) && Math.max(...f.half) < Math.min(...f.full)],
  ['arrow stays in the ground', 'stuck', (f) => f.stuck === true],
  ['arrow can be picked up', 'collected', (f) => f.collected === true],
  ['snowball shoves the pig', 'shoved', (f) => f.shoved === true],
  // 80 eggs: one in eight hatches, now and then four.
  ['eggs hatch chicks', 'chicks', (f) => between(f.chicks, 2, 28)],
  ['skeleton shoots every 40 to 80 ticks', 'skeleton', (f) => all(f.skeleton.gaps, 40, 80)],
  ['skeleton hits for 2 to 5 on easy', 'skeleton', (f) => all(f.skeleton.hits, 1.5, 5.5)],
  ['skeleton keeps its distance', 'skeleton', (f) => f.skeleton.distance > 3],
  ['creeper explodes after its fuse', 'blast', (f) => between(f.blast.fuse, 28, 55) && f.blast.gone],
  ['creeper blast hurts', 'blast', (f) => between(f.blast.lost, 8, 20)],
  ['creeper blast breaks blocks', 'blast', (f) => between(f.blast.blocks, 220, 440)],
  ['no crater with mobGriefing false', 'tame', (f) => f.tame.blocks === 0 && f.tame.fuse > 0],
  ['spider bites for 2 at night', 'spiderNight', (f) => between(f.spiderNight, 1.5, 2.5)],
  ['spider leaves players alone by day', 'spiderDay', (f) => f.spiderDay === 0],
  ['iron golem kills a zombie', 'golem', (f) => f.golem.killed && f.golem.guard],
  ['villager runs from a zombie', 'villager', (f) => f.villager.fled > 3],
  ['zombie goes after the villager', 'villager', (f) => f.villager.followed > 1],
]

for (const [name, run] of Object.entries(runs)) {
  ok(run.errors.length === 0, `${name}: no bot errors ${run.errors.join(';')}`)
  for (const [label, key, test] of CHECKS) {
    const value = run.facts[key]
    ok(value !== undefined && test(run.facts), `${name}: ${label} ${show(value)}`)
  }
}

process.exit(bad === 0 ? 0 : 1)
