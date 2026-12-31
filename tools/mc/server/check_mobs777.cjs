'use strict'
// Judges bot777_mobs.cjs: vanilla 26.3 first, Firn second. Metadata is compared entry by entry for the value types mobs use.
const fs = require('fs')

const [vanillaFile, firnFile, ...flags] = process.argv.slice(2)
const load = (f) => JSON.parse(fs.readFileSync(f, 'utf8'))
const vanilla = load(vanillaFile)
const firn = load(firnFile)
// Negative control: a falsified entity type has to be noticed.
if (flags.includes('--falsify')) firn.mobs.pig.type += 1

const END = 0xff
const HEALTH = 9
// 26.3 serializer ids: byte, int, float, boolean, pose.
const varintAt = (b, at) => { let v = 0; let s = 0; let x; do { x = b[at++]; v |= (x & 127) << s; s += 7 } while (x & 128); return [v, at] }
const READERS = {
  0: (b, at) => [b[at], at + 1],
  1: varintAt,
  3: (b, at) => [b.readFloatBE(at), at + 4],
  8: (b, at) => [b[at] === 1, at + 1],
  20: varintAt,
}
let bad = 0

function ok(cond, message) {
  console.log((cond ? '  ok    ' : '  FAIL  ') + message)
  if (!cond) bad++
}

// Entries up to the first serializer this gate does not read.
function entries(hex) {
  const b = Buffer.from(hex || 'ff', 'hex')
  const out = {}
  let at = 0
  while (at < b.length && b[at] !== END) {
    const index = b[at]
    const read = READERS[b[at + 1]]
    if (!read) break
    const [value, next] = read(b, at + 2)
    out[index] = value
    at = next
  }
  return out
}

for (const [species, mob] of Object.entries(vanilla.mobs)) {
  const mine = firn.mobs[species]
  ok(mob && mine && mob.type === mine.type, `${species}: entity type firn ${mine && mine.type} vanilla ${mob && mob.type}`)
  if (!mob || !mine) continue
  const a = entries(mob.meta)
  const b = entries(mine.meta)
  ok(a[HEALTH] !== undefined && a[HEALTH] === b[HEALTH], `${species}: health firn ${b[HEALTH]} vanilla ${a[HEALTH]}`)
}
const healths = (run) => run.fall.health.map((m) => entries(m)[HEALTH]).filter((v) => v !== undefined)
for (const [name, run] of [['vanilla', vanilla], ['firn', firn]]) {
  ok(run.fall.damaged && run.fall.died && healths(run).includes(0), `${name}: the falling pig is hurt and dies, health ${JSON.stringify(healths(run))}`)
}

process.exit(bad === 0 ? 0 : 1)
