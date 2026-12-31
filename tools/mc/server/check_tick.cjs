'use strict'
// usage: check_tick.cjs <run.json> [vanilla.json|- [wrong]]
const fs = require('fs')

const [aFile, bFile, wrong] = process.argv.slice(2)
const load = (f) => JSON.parse(fs.readFileSync(f, 'utf8'))
const a = load(aFile)
const b = bFile && bFile !== '-' ? load(bFile) : null
let bad = 0
const fail = (m) => { console.log('  FAIL  ' + m); bad++ }
const ok = (m) => console.log('  ok    ' + m)

if (a.errors.length || a.kicked) fail('errors ' + JSON.stringify(a.errors) + ' kicked ' + a.kicked)

// Ground blocks count here, which the circuit checks leave out.
function lastState(run, key) {
  const hits = run.events.filter((e) => `${e.x},${e.y},${e.z}` === key)
  return hits.length ? hits[hits.length - 1].state : null
}

// Tool results are read before random ticks can change them again.
const before = (run) => {
  const mark = run.marks.find((m) => m.name === 'TICK')
  return { events: run.events.filter((e) => !mark || e.t < mark.t), marks: run.marks }
}
const TOOLS = {
  'hoe grass': '1,-1,2', 'hoe coarse dirt': '0,-1,2', 'axe strips log': '-1,0,2', 'axe scrapes copper': '-2,0,2',
  'axe unwaxes copper': '-3,0,2', 'shovel path': '1,-1,-2', 'shovel douses fire': '-1,0,-2', 'bone meal wheat': '0,0,-3',
  'bone meal torchflower': '2,0,-3', 'bone meal berries': '-2,0,-3',
}
const USES = {
  'door opens': '-3,0,0', 'door upper half follows': '-3,1,0', 'trapdoor opens': '-3,0,-1', 'gate opens away': '-3,0,1',
  'cake bitten': '-2,0,1', 'bucket fills cauldron': '-2,0,-1', 'bucket scoops lava': '2,0,0', 'detector inverts': '2,0,1',
  'powered gate': '3,0,3', 'powered trapdoor': '-4,0,3',
}
const PISTONS = {
  'piston arm': '-4,1,-6', 'pushed stone': '-3,1,-6', 'pushed cobble': '-2,1,-6', 'piston base out': '-5,1,-6',
  'sticky base back': '-5,1,-8', 'sticky pulls back': '-4,1,-8', 'sticky left place': '-3,1,-8',
  'slime back': '-4,1,-10', 'slime drags ahead': '-3,1,-10', 'slime drags above': '-4,2,-10',
  'too long stays': '-5,1,-12', 'stone into torch': '-3,1,-14',
  'honey stays on slime': '-4,2,-16', 'slime without honey back': '-4,1,-16', 'obsidian blocks': '-5,1,-18',
}
// The stroke itself, read before the redstone blocks go away again: the end state alone equals the start for sticky pistons.
const stroked = (run) => {
  const mark = run.marks.find((m) => m.name.startsWith('Q'))
  return { events: run.events.filter((e) => !mark || e.t < mark.t), marks: run.marks }
}
const OUT = {
  'sticky extended': '-5,1,-8', 'sticky pushed': '-3,1,-8', 'slime pushed': '-3,1,-10', 'slime pushed ahead': '-2,1,-10',
  'slime pushed above': '-3,2,-10',
}
const TICKS = {
  'wheat ripens': '2,0,6', 'beetroot ripens': '4,0,6', 'carrots ripen': '3,0,7', 'wet farmland': '3,-1,5', 'dry farmland': '-9,-1,0',
  'cane second': '10,1,0', 'cane third': '10,2,0', 'cactus second': '-6,1,6', 'cactus third': '-6,2,6', 'nether wart': '-6,0,-6',
  'berries': '-3,0,-7', 'leaves decay': '-3,3,9', 'placed leaves stay': '0,3,9', 'grass spreads': '7,-1,7', 'covered grass dies': '7,-1,-7',
  'mycelium spreads': '11,-1,-6', 'ice melts': '0,0,20', 'walled ice stays': '6,1,20', 'snow melts': '6,0,11', 'stem fruits': '-11,0,-6', 'vine grows down': '-10,0,11',
}
// The side the pumpkin lands on is a dice roll.
// Nor do cane and cactus ages: vanilla writes them unsent, so what the client sees depends on the tick they grew in.
const plain = (s) => {
  if (!s) return s
  if (s.startsWith('attached_pumpkin_stem')) return 'attached_pumpkin_stem'
  return /^(cactus|sugar_cane)\[/.test(s) ? s.split('[')[0] : s
}

function compare(group, run, other) {
  for (const [name, key] of Object.entries(group)) {
    const got = plain(lastState(run, key))
    if (!other) { if (got === null) fail(`${name}: nothing happened at ${key}`); continue }
    const want = plain(lastState(other, key))
    if (got === want && got !== null) ok(`${name}: ${got}`)
    else fail(`${name}: ${got} vanilla ${want}`)
  }
}
compare(TOOLS, before(a), b && before(b))
compare(USES, before(a), b && before(b))
compare(PISTONS, before(a), b && before(b))
compare(OUT, stroked(a), b && stroked(b))
compare(TICKS, a, b)
if (wrong && lastState(a, TICKS['wheat ripens']) !== 'wheat[age=0]') fail('wheat is not age 0 (expected by the control)')
process.exit(bad ? 1 : 0)
