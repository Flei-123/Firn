'use strict'
// Fills the ground around one creative bot with mobs from spawn eggs, then stays so that the server can measure its ticks.
const path = require('path')
const root = process.env.MCBOT_MODULES || '/root/firn/tools/mcserver/node_modules'
const mc = require(path.join(root, 'minecraft-protocol'))
const data = require(path.join(root, 'minecraft-data'))('1.20.1')

const [host, portArg, countArg, stayArg] = process.argv.slice(2)
const want = parseInt(countArg, 10)
const SPECIES = ['pig', 'cow', 'sheep', 'chicken', 'zombie']
let pos = null
let spawned = 0

const c = mc.createClient({ host, port: parseInt(portArg, 10), username: 'PerfBot', auth: 'offline', version: '1.20.1', hideErrors: true })
c.on('packet', (d, meta) => {
  if (meta.state !== 'play') return
  if (meta.name === 'spawn_entity') spawned++
  if (meta.name !== 'position') return
  if (!pos) pos = { x: d.x, y: d.y, z: d.z }
  c.write('teleport_confirm', { teleportId: d.teleportId })
  c.write('position_look', { x: d.x, y: d.y, z: d.z, yaw: 0, pitch: 0, onGround: true })
})

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))

async function run() {
  while (!pos) await sleep(100)
  await sleep(2000)
  // MOB_PERF_NO_SPAWN=1 measures the mobs alone, without the natural spawner.
  if (process.env.MOB_PERF_NO_SPAWN) c.chat('/gamerule doMobSpawning false')
  const ground = Math.floor(pos.y) - 1
  for (let i = 0; i < want; i++) {
    const item = data.itemsByName[SPECIES[i % SPECIES.length] + '_spawn_egg'].id
    c.write('set_creative_slot', { slot: 36, item: { present: true, itemId: item, itemCount: 1 } })
    const x = Math.floor(pos.x) - 4 + (i % 9)
    const z = Math.floor(pos.z) - 4 + (Math.floor(i / 9) % 9)
    c.write('block_place', { hand: 0, location: { x, y: ground, z }, direction: 1, cursorX: 0.5, cursorY: 1, cursorZ: 0.5, insideBlock: false, sequence: i + 1 })
    await sleep(60)
  }
  await sleep(parseInt(stayArg, 10) * 1000)
  console.log('spawned=' + spawned)
  process.exit(0)
}

run()
