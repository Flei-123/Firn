'use strict'
// Judges bot_mob_spawner.cjs: the recording of vanilla, then of Firn.
const fs = require('fs')

const [vanillaFile, firnFile, ...flags] = process.argv.slice(2)
const load = (f) => JSON.parse(fs.readFileSync(f, 'utf8'))
const runs = { vanilla: load(vanillaFile), firn: load(firnFile) }
// Negative control: a mob bred while nobody is near has to be noticed.
if (flags.includes('--falsify')) runs.firn.facts.far = 1

// Vanilla BaseSpawner defaults, with a few ticks of slack for what the client sees.
const FIRST_BATCH_BY = 60
const DELAY = { min: 195, max: 810 }
const MAX_BATCH = 4
const SPREAD = 4.6
const HEIGHTS = { lo: -1.1, hi: 1.6 }
let bad = 0

function ok(cond, message) {
  console.log((cond ? '  ok    ' : '  FAIL  ') + message)
  if (!cond) bad++
}

// Births closer together than this belong to one batch.
function batches(born) {
  const out = []
  for (const b of [...born].sort((a, c) => a.tick - c.tick)) {
    const last = out[out.length - 1]
    if (last && b.tick - last.tick < 20) last.size++
    else out.push({ tick: b.tick, size: 1 })
  }
  return out
}

for (const [name, run] of Object.entries(runs)) {
  const f = run.facts
  ok(run.errors.length === 0, `${name}: no bot errors ${run.errors.join(';')}`)
  if (!f.born || f.far === undefined || f.stoneSilverfish === undefined) {
    ok(false, `${name}: all measurements taken`)
    continue
  }
  ok(f.type === 'minecraft:zombie', `${name}: the egg tells clients what is bred (${f.type})`)
  const b = batches(f.born)
  const gaps = b.slice(1).map((x, i) => x.tick - b[i].tick)
  ok(b.length >= 2 && b[0].tick > 5 && b[0].tick <= FIRST_BATCH_BY, `${name}: first batch after the start delay (tick ${b[0]?.tick}, ${b.length} batches)`)
  ok(b.every((x) => x.size <= MAX_BATCH), `${name}: at most ${MAX_BATCH} per batch ${b.map((x) => x.size)}`)
  ok(gaps.every((g) => g >= DELAY.min) && gaps.filter((g) => g <= DELAY.max).length > 0, `${name}: delays between batches ${gaps}`)
  const out = f.born.filter((m) => Math.abs(m.x) > SPREAD || Math.abs(m.z) > SPREAD || m.y < HEIGHTS.lo || m.y > HEIGHTS.hi)
  ok(out.length === 0, `${name}: born around the block ${JSON.stringify(out.slice(0, 3))}`)
  ok(f.effects > 0, `${name}: spawn effect sent (${f.effects})`)
  ok(f.far === 0, `${name}: none without a player in range (${f.far})`)
  ok(f.lit === 0, `${name}: no zombies in bright light (${f.lit})`)
  ok(f.litSilverfish === 0, `${name}: no silverfish on grass in bright light (${f.litSilverfish})`)
  ok(f.stoneSilverfish > 0, `${name}: silverfish on stone in bright light (${f.stoneSilverfish})`)
}

process.exit(bad === 0 ? 0 : 1)
