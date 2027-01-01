// SPDX-License-Identifier: MPL-2.0
// Reduces a run of bot_weather.cjs to facts that do not depend on the dice and compares them.
//   node check_weather.cjs snow|rain run.json [reference.json] [wrong]
'use strict'
const fs = require('fs')
const { CAULDRONS, OPEN_POOL, COVERED_POOL, LIT_POOL, DRIPS } = require('./scene.cjs')

const EXPECT = {
  snow: { openPool: 'ice', firstIceAtEdge: true, coveredPool: 'water', litPool: 'water', snowLayers: 'up to 2', cauldrons: 'powder_snow_cauldron', drips: 'water_cauldron[level=3] lava_cauldron' },
  rain: { openPool: 'water', firstIceAtEdge: false, coveredPool: 'water', litPool: 'water', snowLayers: 'none', cauldrons: 'water_cauldron', drips: 'water_cauldron[level=3] lava_cauldron' },
}

const within = (area, e) => e.x >= area.x[0] && e.x <= area.x[1] && e.z >= area.z[0] && e.z <= area.z[1]
const onEdge = (area, e) => e.x === area.x[0] || e.x === area.x[1] || e.z === area.z[0] || e.z === area.z[1]

function facts(file) {
  const run = JSON.parse(fs.readFileSync(file, 'utf8'))
  if (run.errors.length || run.kicked) throw new Error(`${file}: ${run.errors.join('; ') || run.kicked}`)
  const last = new Map()
  for (const e of run.events) last.set(`${e.x},${e.y},${e.z}`, e)
  const final = [...last.values()]
  const pool = (area) => (final.some((e) => e.y === -1 && within(area, e) && e.state === 'ice') ? 'ice' : 'water')
  const ice = run.events.find((e) => e.y === -1 && within(OPEN_POOL, e) && e.state === 'ice')
  const layers = run.events.map((e) => /^snow\[layers=(\d)\]$/.exec(e.state)).filter(Boolean).map((m) => Number(m[1]))
  const filled = final.filter((e) => e.y === 0 && within(CAULDRONS, e) && e.state !== 'cauldron')
  const kinds = [...new Set(filled.map((e) => e.state.replace(/\[.*/, '')))].sort()
  const drips = DRIPS.map((d) => (last.get(`${d.x},0,${d.z}`) || {}).state)
  return {
    openPool: pool(OPEN_POOL),
    firstIceAtEdge: ice ? onEdge(OPEN_POOL, ice) : false,
    coveredPool: pool(COVERED_POOL),
    litPool: pool(LIT_POOL),
    snowLayers: layers.length ? `up to ${Math.max(...layers)}` : 'none',
    cauldrons: kinds.join(' ') || 'none',
    drips: drips.join(' '),
  }
}

const [biome, file, reference, mode] = process.argv.slice(2)
const got = facts(file)
const want = reference && reference !== '-' ? facts(reference) : { ...EXPECT[biome] }
if (mode === 'wrong') want.cauldrons = 'lava_cauldron'
let bad = 0
for (const key of Object.keys(EXPECT[biome])) {
  const ok = got[key] === want[key] && (mode === 'wrong' || got[key] === EXPECT[biome][key])
  if (!ok) bad++
  console.log(`  ${ok ? 'ok  ' : 'FAIL'}  ${key}: ${got[key]}${ok ? '' : ` (expected ${want[key]})`}`)
}
process.exit(bad ? 1 : 0)
