'use strict'
// Compares the measurements of bot_mobai.cjs: vanilla first, Firn second. Random values are judged as ranges around the vanilla rules
// and every rule is applied to vanilla too, so a wrong expectation cannot pass unnoticed.
const fs = require('fs')

const [vanillaFile, firnFile, ...flags] = process.argv.slice(2)
const load = (f) => JSON.parse(fs.readFileSync(f, 'utf8'))
const runs = { vanilla: load(vanillaFile), firn: load(firnFile) }
// Negative control: a falsified fall result has to be noticed.
if (flags.includes('--falsify')) runs.firn.facts.fall.pig += 1

// Per kill, from the vanilla loot tables without looting enchantment: [min, max] of each drop; `rare` items may be missing entirely.
const LOOT = {
  pig: { porkchop: [1, 3] },
  cow: { beef: [1, 3], leather: [0, 2] },
  chicken: { chicken: [1, 1], feather: [0, 2] },
  sheep: { mutton: [1, 2], wool: [1, 1] },
  zombie: { rotten_flesh: [0, 2] },
}
// Rare zombie drops, and the weapon a vanilla zombie now and then carries (Firn mobs carry no equipment yet).
// A vanilla zombie that carries equipment is worth up to 3 more per slot.
const EQUIPPED_XP = 15
const RARE = ['iron_ingot', 'carrot', 'potato', 'iron_sword', 'iron_shovel']
// Highest experience of a kill. Orbs that merge on the spot are not announced, so single kills may read lower.
const XP = { pig: 3, cow: 3, chicken: 3, sheep: 3, zombie: 5 }
const MEAN_TOLERANCE = 0.75
const EGG_CHICKENS = 40
let bad = 0

function ok(cond, message) {
  console.log((cond ? '  ok    ' : '  FAIL  ') + message)
  if (!cond) bad++
}

const median = (list) => [...list].sort((a, b) => a - b)[Math.floor(list.length / 2)]
const mean = (list) => list.reduce((s, v) => s + v, 0) / list.length
const within = (v, [low, high]) => v >= low && v <= high
const near = (a, b, tolerance) => Math.abs(a - b) <= tolerance
const fmt = (v) => JSON.stringify(v)

// `rule` judges one server; `match` (optional) relates the two.
function both(title, pick, rule, match) {
  const values = {}
  for (const [name, run] of Object.entries(runs)) {
    try { values[name] = pick(run.facts) } catch (e) { values[name] = undefined }
    ok(values[name] !== undefined && rule(values[name]), `${title} (${name}) ${fmt(values[name])}`)
  }
  if (match && values.vanilla !== undefined && values.firn !== undefined) ok(match(values.firn, values.vanilla), `${title}: firn matches vanilla`)
}

const dropCounts = (kills, item) => kills.filter((k) => !k.baby).map((k) =>
  Object.entries(k.drops).filter(([name]) => name === item || name.endsWith('_' + item)).reduce((s, [, n]) => s + n, 0))

function loot() {
  for (const [species, items] of Object.entries(LOOT)) {
    for (const [item, range] of Object.entries(items)) {
      both(`loot ${species}: ${item} per kill`, (f) => {
        const counts = dropCounts(f.loot[species], item)
        return { min: Math.min(...counts), max: Math.max(...counts), mean: +mean(counts).toFixed(2), kills: counts.length }
      }, (v) => v.kills >= 15 && v.min >= range[0] && v.max <= range[1], (a, b) => near(a.mean, b.mean, MEAN_TOLERANCE))
    }
    both(`loot ${species}: no other items`, (f) => [...new Set(f.loot[species].flatMap((k) => Object.keys(k.drops)))]
      .filter((n) => !Object.keys(items).some((i) => n === i || n.endsWith('_' + i)) && !(species === 'zombie' && RARE.includes(n))), (v) => v.length === 0)
    both(`loot ${species}: experience`, (f) => [...new Set(f.loot[species].filter((k) => !k.baby).map((k) => k.xp))].sort(),
      // Animals pay 1 to 3 by chance; only the zombie's 5 is fixed, so only there must the top value show up.
      (v) => v.every((xp) => within(xp, [0, XP[species] + (species === 'zombie' ? EQUIPPED_XP : 0)])) &&
        (species === 'zombie' ? v.includes(XP[species]) : v.some((xp) => xp > 0)))
  }
}

function cooldown() {
  both('cooldown: hit right after a swing', (f) => f.cooldown.early, (v) => within(v, [1.2, 1.9]))
  both('cooldown: charged hit', (f) => f.cooldown.full, (v) => v > 6, (a, b) => near(a, b, 0.01))
}

function critical() {
  both('critical hit', (f) => f.critical, (v) => v > 10, (a, b) => near(a, b, 0.01))
}

function sweep() {
  both('sweep: neighbour of a charged hit loses', (f) => f.sweep.charged, (v) => v.filter((lost) => lost === 1).length >= 2)
  both('sweep: none without charge', (f) => f.sweep.empty, (v) => v.every((lost) => lost === 0))
}

function knockback() {
  for (const kind of ['plain', 'sprint']) {
    both(`knockback ${kind}: horizontal, upward`, (f) => [median(f.knockback[kind].map((s) => s.flat)), median(f.knockback[kind].map((s) => s.up))]
      .map((v) => +v.toFixed(3)), (v) => v[0] > 0.2, (a, b) => near(a[0], b[0], 0.08) && near(a[1], b[1], 0.08))
  }
}

function breed() {
  both('breeding: hearts, calf, experience, no second love', (f) => f.breed,
    (v) => v.hearts && v.born && v.calves === 1 && within(v.ticks, [40, 250]) && within(v.xp, [1, 7]) && !v.againHearts, (a, b) => near(a.ticks, b.ticks, 100))
}

function tempt() {
  both('tempting: distance to the wheat', (f) => +f.tempt.toFixed(2), (v) => v <= 3.5)
}

function follow() {
  both('follow parent: calf goes to the only grown cow', (f) => f.follow, (v) => v.calf && v.before >= 4 && v.after <= 3.5)
}

function eggs() {
  both('eggs laid', (f) => f.eggs, (v) => {
    const p = Math.max(0, Math.min(1, (v.ticks - 6000) / 6000))
    const spread = 4 * Math.sqrt(EGG_CHICKENS * p * (1 - p))
    return v.ticks >= 7500 && within(v.laid, [EGG_CHICKENS * p - spread, EGG_CHICKENS * p + spread])
  })
}

function fall() {
  for (const species of ['pig', 'cow', 'zombie', 'chicken']) {
    both(`fall: ${species}`, (f) => f.fall[species], () => true, (a, b) => a === b)
  }
}

function hazards() {
  const inFire = (v) => v.lost.filter((d) => !d.after)
  const burning = (v) => v.lost.filter((d) => d.after)
  both('fire: damage while standing in it', (f) => f.fire, (v) => within(inFire(v).length, [2, 4]) && v.lost[0].lost === 1,
    (a, b) => near(inFire(a).length, inFire(b).length, 1))
  both('fire: burning on after it is gone', (f) => f.fire, (v) => within(burning(v).length, [5, 9]) && burning(v).every((d) => d.lost <= 1),
    (a, b) => near(burning(a).length, burning(b).length, 2))
  both('lava: damage and death', (f) => f.lava, (v) => v.dead && v.lost[0].lost === 4)
  both('drowning: first damage and interval', (f) => [f.drown[0].tick, f.drown[1].tick - f.drown[0].tick, f.drown[0].lost],
    (v) => within(v[0], [280, 390]) && within(v[1], [15, 30]) && v[2] === 2, (a, b) => near(a[0], b[0], 40))
}

function cooked() {
  both('burning pig drops cooked meat', (f) => f.cooked, (v) => v.includes('cooked_porkchop') && !v.includes('porkchop'))
}

function sun() {
  both('sun: ticks until zombies burn (median), lit, under a roof',
    (f) => ({ median: median(f.sun.lit.filter((t) => t >= 0)), lit: f.sun.lit.filter((t) => t >= 0).length, roofed: f.sun.roofed }),
    (v) => within(v.median, [1, 90]) && v.lit >= 11 && !v.roofed)
  both('sun: health after ten seconds (median)', (f) => median(f.sun.health), (v) => within(v, [8, 16]), (a, b) => near(a, b, 3))
}

function bite() {
  both('zombie bite: damage and interval on easy', (f) => [f.bite[0].lost, f.bite[1].lost, f.bite[1].tick - f.bite[0].tick],
    (v) => v[0] === 2.5 && v[1] === 2.5 && within(v[2], [15, 45]))
}

function select() {
  both('selectors: cows and pigs after each command', (f) => [f.select.start, f.select.pigsKilled, f.select.noneInReach, f.select.nearest, f.select.cleared],
    (v) => fmt(v) === fmt([[3, 3], [3, 0], [3, 0], [2, 0], [0, 0]]), (a, b) => fmt(a) === fmt(b))
  both('selectors: /damage reaches a mob', (f) => Math.min(...f.select.hurt), (v) => v === 6, (a, b) => a === b)
  both('selectors: /tp moves a mob', (f) => f.select.moved, (v) => v === true)
}

function unload() {
  both('unload: cow and arrow are gone far away', (f) => [f.unload.away.cows, f.unload.away.arrows], (v) => v[0] === 0 && v[1] === 0)
  both('unload: the same cow and arrow are back', (f) => [f.unload.before.cows, f.unload.before.arrows, f.unload.after.cows, f.unload.after.arrows,
    f.unload.after.health], (v) => fmt(v) === fmt([1, 1, 1, 1, 7]), (a, b) => fmt(a) === fmt(b))
}

function species() {
  for (const name of ['slime', 'magma']) {
    both(`${name}: sizes and health`, (f) => [f[name].sizes, f[name].healthFits], (v) => v[1] === true && v[0].every((s) => [1, 2, 4].includes(s)) && v[0].length >= 2)
    both(`${name}: splits into two to four of half the size`, (f) => f[name].split,
      (v) => v.children >= 2 && v.children <= 4 && fmt(v.sizes) === fmt([v.parent / 2]))
  }
  both('cave spider: health and poison on normal', (f) => [f.caveSpider.health, f.caveSpider.poisoned], (v) => v[1] === true,
    (a, b) => fmt(a) === fmt(b))
}

// One entry per scenario of bot_mobai.cjs; a partial run judges only what it measured.
const CHECKS = { loot, cooldown, critical, sweep, knockback, breed, tempt, follow, eggs, fall, hazards, cooked, sun, bite, select, unload, species }
const only = flags.filter((f) => !f.startsWith('--'))

for (const [name, run] of Object.entries(runs)) {
  ok(run.errors.length === 0, `${name}: no bot errors ${run.errors.join(';')}`)
  for (const [key, value] of Object.entries(run.facts)) if (key.startsWith('error_')) ok(false, `${name}: ${key} ${value.split('\n')[0]}`)
}
for (const [name, check] of Object.entries(CHECKS)) if (only.length === 0 || only.includes(name)) check()

process.exit(bad === 0 ? 0 : 1)
