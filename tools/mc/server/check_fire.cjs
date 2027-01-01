'use strict'
// usage: check_fire.cjs <run.json> [vanilla.json|- [wrong]]
const fs = require('fs')

const [aFile, bFile, wrong] = process.argv.slice(2)
const load = (f) => JSON.parse(fs.readFileSync(f, 'utf8'))
const a = load(aFile)
const b = bFile && bFile !== '-' ? load(bFile) : null
let bad = 0
const fail = (m) => { console.log('  FAIL  ' + m); bad++ }

if (a.errors.length || a.kicked) fail('errors ' + JSON.stringify(a.errors) + ' kicked ' + a.kicked)

// The block states as they were at a mark. Fire age is up to the dice and left out.
function world(run, mark) {
  const m = run.marks.find((e) => e.name === mark)
  const last = new Map()
  for (const e of run.events) if (m && e.t <= m.t) last.set(`${e.x},${e.y},${e.z}`, e.state.replace(/age=\d+,?/, ''))
  return (x, y, z) => last.get(`${x},${y},${z}`) || 'air'
}

const name = (s) => s.split('[')[0]
const count = (w, block, x1, y1, z1, x2, y2, z2) => {
  let n = 0
  for (let x = x1; x <= x2; x++) {
    for (let y = y1; y <= y2; y++) {
      for (let z = z1; z <= z2; z++) if (name(w(x, y, z)) === block) n++
    }
  }
  return n
}

// [name, mark, reading, what vanilla does]
const CASES = [
  ['doFireTick false keeps the wool', 'OFF', (w) => count(w, 'white_wool', -13, 0, -1, -11, 0, 1), 9],
  ['doFireTick false keeps the fire', 'OFF', (w) => name(w(-12, 1, 0)), 'fire'],
  // how much of it burns before the flames die is chance, on vanilla too
  ['wool burns', 'END', (w) => count(w, 'white_wool', -21, 0, -1, -19, 0, 1) < 9, true],
  ['fire without fuel dies', 'END', (w) => name(w(-8, 0, 8)), 'air'],
  ['netherrack burns forever', 'END', (w) => name(w(-4, 1, 8)), 'fire'],
  ['soul fire stays on soul sand', 'END', (w) => name(w(0, 1, 8)), 'soul_fire'],
  ['soul fire goes with its soul soil', 'END', (w) => name(w(4, 1, 8)), 'air'],
  ['fire goes with its netherrack', 'END', (w) => name(w(8, 1, 8)), 'air'],
  ['fire in mid air goes out', 'END', (w) => name(w(12, 3, 8)), 'air'],
  ['lava sets the ceiling alight', 'END', (w) => count(w, 'oak_planks', -12, 2, -12, -8, 2, -8) < 25, true],
  ['fire primes tnt', 'END', (w) => name(w(21, 1, 0)), 'air'],
  ['flint and steel on stone', 'LIT', (w) => w(2, 0, 2), null],
  ['flint and steel on soul soil', 'LIT', (w) => w(0, 0, 2), null],
  ['flint and steel lights a campfire', 'LIT', (w) => w(-2, 0, 2), null],
  ['flint and steel lights a candle', 'LIT', (w) => w(-2, 0, -2), null],
  ['fire charge on stone', 'LIT', (w) => w(2, 0, -2), null],
  ['flames cling under wool', 'LIT', (w) => w(0, 1, -2), null],
  ['rain puts fires out', 'RAIN', (w) => [0, 1, 2, 3].filter((i) => name(w(-8 + 3 * i, 1, 14)) === 'fire').length, 0],
  ['netherrack burns in rain', 'RAIN', (w) => name(w(6, 1, 14)), 'fire'],
]

for (const [label, mark, read, expected] of CASES) {
  if (!a.marks.some((m) => m.name === mark)) {
    fail(`${label}: not run`)
    continue
  }
  const got = JSON.stringify(read(world(a, mark)))
  // A null expectation is only known from vanilla.
  let want = b ? JSON.stringify(read(world(b, mark))) : expected === null ? got : JSON.stringify(expected)
  if (wrong && label === 'netherrack burns forever') want = '"air"'
  if (got === want) console.log(`  ok    ${label} ${got}`)
  else fail(`${label}: ${got}, want ${want}`)
}
process.exit(bad ? 1 : 0)
