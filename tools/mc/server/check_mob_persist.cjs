'use strict'
// Judges bot_mob_persist.cjs: files of the write and read life of vanilla, then of Firn.
const fs = require('fs')

const [vWrite, vRead, fWrite, fRead, ...flags] = process.argv.slice(2)
const load = (f) => JSON.parse(fs.readFileSync(f, 'utf8'))
const runs = { vanilla: [load(vWrite), load(vRead)], firn: [load(fWrite), load(fRead)] }
// Negative control: a mob that lost its health over the restart has to be noticed.
if (flags.includes('--falsify')) runs.firn[1].facts.mobs.find((m) => m.species === 'pig').health += 1

// Penned mobs can only shuffle inside their one block.
const SHUFFLE = 0.6
const EXPECTED = ['chicken', 'cow', 'cow baby', 'pig', 'sheep', 'zombie']
let bad = 0

function ok(cond, message) {
  console.log((cond ? '  ok    ' : '  FAIL  ') + message)
  if (!cond) bad++
}

const label = (m) => m.species + (m.baby ? ' baby' : '')
const look = (m) => JSON.stringify([label(m), m.health, m.wool])

for (const [name, [write, read]] of Object.entries(runs)) {
  ok(write.errors.length === 0 && read.errors.length === 0, `${name}: no bot errors ${write.errors.concat(read.errors).join(';')}`)
  const before = write.facts.mobs || []
  const after = read.facts.mobs || []
  ok(JSON.stringify(before.map(label)) === JSON.stringify(EXPECTED), `${name}: set up ${before.map(label).join(', ')}`)
  ok(JSON.stringify(after.map(label)) === JSON.stringify(EXPECTED), `${name}: after the restart ${after.map(label).join(', ')}`)
  for (const [i, mob] of before.entries()) {
    const again = after[i]
    const same = again && look(mob) === look(again) && Math.hypot(mob.x - again.x, mob.z - again.z) <= SHUFFLE && Math.abs(mob.y - again.y) <= SHUFFLE
    ok(same, `${name}: ${label(mob)} ${look(mob)} -> ${again ? look(again) : 'gone'}`)
  }
}
const hurt = (run) => (run[1].facts.mobs || []).find((m) => m.species === 'pig')
ok(hurt(runs.vanilla) && hurt(runs.firn) && hurt(runs.vanilla).health === hurt(runs.firn).health, 'hurt pig: firn matches vanilla')
const shorn = (run) => ((run[1].facts.mobs || []).find((m) => m.species === 'sheep') || {}).wool & 16
ok(shorn(runs.vanilla) === 16 && shorn(runs.firn) === 16, 'shorn sheep stays shorn on both')

process.exit(bad === 0 ? 0 : 1)
