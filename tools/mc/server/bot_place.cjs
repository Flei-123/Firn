'use strict'
// The "place" gate: several creative players share a grid of cells, play the clicks of one case per cell and report the block
// states every cell ends up with. Usage: bot_place.cjs host port [item regex]
const path = require('path')
const root = process.env.MCBOT_MODULES || '/root/firn/tools/mcserver/node_modules'
const data = require(path.join(root, 'minecraft-data'))('1.20.1')
// The "support" gate walks the same grid with its own cases.
const { buildCases } = require(process.env.PLACE_CASES || './place_cases.cjs')
const { PlaceBot } = require('./place_bot.cjs')

// A case builds from -1 to 2 around its cell; the block left between cells keeps a neighbour's sliding item out of its window.
const SPACING = 5
// Players work side by side in the same server ticks, which makes a loaded server bearable.
const PLAYERS = Number(process.env.PLACE_PLAYERS || 12)
// Low enough for the bucket to reach into a hole, high enough above the ceiling block.
const HOVER = 2.2
const HOVER_CEILING = 3.2
// Ticks waited at the end for falling blocks and dying corals (the slowest takes 100).
const SETTLE_TICKS = 140
const SPAWN_WAIT_MS = 4000
const JOIN_TIMEOUT_MS = 900000

const [host, portArg, filterArg] = process.argv.slice(2)
const cases = partOf(buildCases(data, filterArg ? new RegExp(filterArg) : null), process.env.PLACE_PART)
const columns = Math.ceil(Math.sqrt(cases.length))
const errors = []
let base = null

// "2/3" keeps the second third. Runs that litter items have to be split: the Firn server holds 2048 entities.
function partOf(all, part) {
  if (!part) return all
  const [index, count] = part.split('/').map(Number)
  const share = Math.ceil(all.length / count)
  return all.slice((index - 1) * share, index * share)
}

// Serpentine walk, so every step is one cell and the server never calls it too fast.
function cellOf(i) {
  const row = Math.floor(i / columns)
  const col = row % 2 === 0 ? i % columns : columns - 1 - (i % columns)
  const half = Math.floor(columns * SPACING / 2)
  return { x: base.x + col * SPACING - half, z: base.z + row * SPACING - half }
}

// What the flat world holds before the bots touch it.
function untouched(y, state) {
  if (y === base.y - 1) return state === 'grass_block[snowy=false]'
  if (y < base.y - 1) return state === 'dirt'
  return state === 'air'
}

// What dropped inside the cell, as sorted "item" names.
function dropsOf(bot, i) {
  const cell = cellOf(i)
  const names = []
  for (const drop of bot.drops.values()) {
    if (drop.item && drop.x >= cell.x - 1 && drop.x < cell.x + 3 && drop.z >= cell.z - 1 && drop.z < cell.z + 3) names.push(drop.item)
  }
  return [...new Set(names)].sort()
}

function statesOf(world, i) {
  const cell = cellOf(i)
  const out = {}
  for (let dx = -1; dx <= 2; dx++) {
    for (let dz = -1; dz <= 2; dz++) {
      for (let y = base.y - 2; y <= base.y + 3; y++) {
        const state = world.get(`${cell.x + dx},${y},${cell.z + dz}`)
        if (state !== undefined && !untouched(y, state)) out[`${dx},${y - base.y},${dz}`] = state
      }
    }
  }
  return out
}

async function playCase(bot, i) {
  const cell = cellOf(i)
  await bot.walkTo(cell.x + 0.5, base.y + (cases[i].scene === 'ceiling' ? HOVER_CEILING : HOVER), cell.z + 0.5)
  for (const step of cases[i].steps) {
    const at = step.at && { x: cell.x + step.at[0], y: base.y + step.at[1], z: cell.z + step.at[2] }
    await bot.play(step, at)
  }
}

// A player takes one contiguous run of cases, so its own connection has seen everything that happened in its cells.
async function playRun(bot, from, to, results) {
  for (let i = from; i < to; i++) await playCase(bot, i)
  for (let i = 0; i < SETTLE_TICKS; i++) await bot.tick()
  for (let i = from; i < to; i++) results[i] = { item: cases[i].item, scene: cases[i].scene, cell: cellOf(i), states: statesOf(bot.world, i), drops: dropsOf(bot, i) }
}

async function run() {
  const players = Math.min(PLAYERS, cases.length)
  const bots = []
  for (let k = 0; k < players; k++) bots.push(new PlaceBot(host, parseInt(portArg, 10), `PlaceBot${k}`, errors))
  const spawns = await Promise.all(bots.map((b) => b.joined))
  base = { x: Math.floor(spawns[0].x), y: Math.floor(spawns[0].y), z: Math.floor(spawns[0].z) }
  await new Promise((resolve) => setTimeout(resolve, SPAWN_WAIT_MS))
  const results = new Array(cases.length)
  const share = Math.ceil(cases.length / players)
  await Promise.all(bots.map((b, k) => playRun(b, k * share, Math.min(cases.length, (k + 1) * share), results)))
  process.stdout.write(JSON.stringify({ errors, results }), () => { bots.forEach((b) => b.end()); process.exit(0) })
}

setTimeout(() => { if (!base) { console.log(JSON.stringify({ errors: ['no position from server', ...errors], results: [] })); process.exit(1) } }, JOIN_TIMEOUT_MS)
run()
