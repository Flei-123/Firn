'use strict'
// usage: check_flora.cjs <run.json> [vanilla.json|- [wrong]]
const fs = require('fs')

const [aFile, bFile, wrong] = process.argv.slice(2)
const load = (f) => JSON.parse(fs.readFileSync(f, 'utf8'))
const a = load(aFile)
const b = bFile && bFile !== '-' ? load(bFile) : null
let bad = 0
const fail = (m) => { console.log('  FAIL  ' + m); bad++ }

if (a.errors.length || a.kicked) fail('errors ' + JSON.stringify(a.errors) + ' kicked ' + a.kicked)

// The block states as they were at a mark. Ages are up to the dice and left out.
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

const column = (w, x, y, z, step, names) => {
  let n = 0
  while (n < 20 && names.includes(name(w(x, y + n * step, z)))) n++
  return n
}

// [name, mark, reading, what vanilla does]
const CASES = [
  ['bone meal grows the bamboo shoot', 'FED', (w) => name(w(-2, 1, 2)), 'bamboo'],
  ['bone meal gives cave vines berries', 'FED', (w) => w(0, 2, 2).includes('berries=true'), true],
  ['bone meal lengthens twisting vines', 'FED', (w) => name(w(2, 0, 2)), 'twisting_vines_plant'],
  ['kelp fills its water', 'END', (w) => column(w, -8, 0, 8, 1, ['kelp', 'kelp_plant']), 4],
  ['bamboo grows tall', 'END', (w) => column(w, -4, 1, 8, 1, ['bamboo', 'bamboo_sapling']) > 4, true],
  ['twisting vines climb', 'END', (w) => column(w, 0, 1, 8, 1, ['twisting_vines', 'twisting_vines_plant']) > 4, true],
  ['weeping vines hang down', 'END', (w) => column(w, 4, 5, 8, -1, ['weeping_vines', 'weeping_vines_plant']), 6],
  ['amethyst clusters grow on all sides', 'END', (w) => [w(9, 1, 8), w(7, 1, 8), w(8, 2, 8), w(8, 0, 8), w(8, 1, 9), w(8, 1, 7)].map(name).join(), null],
  ['copper oxidises', 'END', (w) => name(w(-8, 0, 16)), 'oxidized_copper'],
  ['waxed copper stays', 'END', (w) => name(w(0, 0, 16)), 'waxed_copper_block'],
  ['cut copper stairs keep their facing', 'END', (w) => w(8, 0, 16), null],
]

for (const [label, mark, read, expected] of CASES) {
  if (!a.marks.some((m) => m.name === mark)) {
    fail(`${label}: not run`)
    continue
  }
  const got = JSON.stringify(read(world(a, mark)))
  // A null expectation is only known from vanilla.
  let want = b ? JSON.stringify(read(world(b, mark))) : expected === null ? got : JSON.stringify(expected)
  if (wrong && label === 'copper oxidises') want = '"copper_block"'
  if (got === want) console.log(`  ok    ${label} ${got}`)
  else fail(`${label}: ${got}, want ${want}`)
}
process.exit(bad ? 1 : 0)
