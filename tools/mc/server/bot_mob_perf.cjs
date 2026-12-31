'use strict'
// Fills the ground around one creative bot with mobs from spawn eggs, then stays so that the server can measure its ticks.
// usage: bot_mob_perf.cjs <host> <port> <mobs> <seconds to stay after spawning>
// Env: MOB_PERF_NAME (player name), MOB_PERF_AT="x z" (teleport there first), MOB_PERF_SETUP="cmd;cmd" (chat before spawning),
//   MOB_PERF_NO_SPAWN=1 (no natural spawner). The stdin line "census" kills the mobs and prints "census=<how many the server had>"; a line starting with / goes to the chat.
const path = require('path')
const readline = require('readline')
const root = process.env.MCBOT_MODULES || '/root/firn/tools/mcserver/node_modules'
const mc = require(path.join(root, 'minecraft-protocol'))
const data = require(path.join(root, 'minecraft-data'))('1.20.1')

const [host, portArg, countArg, stayArg] = process.argv.slice(2)
const want = parseInt(countArg, 10)
const SPECIES = ['pig', 'cow', 'sheep', 'chicken', 'zombie']
const EGG_GAP_MS = 60
const CENSUS_WAIT_MS = 3000
const MOB_TYPES = new Set(SPECIES.map((name) => data.entitiesByName[name].id))
let pos = null
let spawned = 0
// entity id -> whether it is one of the mobs
const live = new Map()
let censusTotal = 0

const username = process.env.MOB_PERF_NAME || 'PerfBot'
const c = mc.createClient({ host, port: parseInt(portArg, 10), username, auth: 'offline', version: '1.20.1', hideErrors: true })
c.on('packet', (d, meta) => {
  if (meta.state !== 'play') return
  if (meta.name === 'spawn_entity') { spawned++; live.set(d.entityId, MOB_TYPES.has(d.type)) }
  if (meta.name === 'entity_destroy') for (const id of d.entityIds) live.delete(id)
  // Command feedback, so that a refused setup command shows up in the log.
  if (meta.name === 'system_chat') {
    console.log('server: ' + d.content)
    censusTotal += killedIn(JSON.parse(d.content))
  }
  if (meta.name !== 'position') return
  pos = { x: d.x, y: d.y, z: d.z }
  c.write('teleport_confirm', { teleportId: d.teleportId })
  c.write('position_look', { x: d.x, y: d.y, z: d.z, yaw: 0, pitch: 0, onGround: true })
})
c.on('end', (reason) => { console.log('disconnected: ' + reason); process.exit(1) })
c.on('error', (err) => { console.log('error: ' + err.message); process.exit(1) })

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))

// firnmc-server answers /kill with text, vanilla with a translation key and its arguments.
function killedIn(message) {
  if (message.translate === 'commands.kill.success.multiple') return Number(message.with[0].text ?? message.with[0])
  if (message.translate === 'commands.kill.success.single') return 1
  const text = /^Killed (\d+) entit/.exec(message.text || '')
  return text ? Number(text[1]) : 0
}

function visibleMobs() {
  return [...live.values()].filter(Boolean).length
}

// A player only hears about the mobs in view, the server's own answer counts them all.
async function census() {
  censusTotal = 0
  for (const name of SPECIES) c.chat('/kill @e[type=' + name + ']')
  await sleep(CENSUS_WAIT_MS)
  console.log('census=' + censusTotal)
}

readline.createInterface({ input: process.stdin }).on('line', (line) => {
  if (line === 'census') census()
  if (line.startsWith('/')) c.chat(line)
})

async function setUp() {
  if (process.env.MOB_PERF_AT) c.chat('/tp @s ' + process.env.MOB_PERF_AT.replace(' ', ` ${Math.floor(pos.y)} `))
  if (process.env.MOB_PERF_NO_SPAWN) c.chat('/gamerule doMobSpawning false')
  for (const command of (process.env.MOB_PERF_SETUP || '').split(';').filter(Boolean)) c.chat(command)
  await sleep(2000)
}

async function run() {
  while (!pos) await sleep(100)
  await sleep(2000)
  await setUp()
  const centre = pos
  const ground = Math.floor(centre.y) - 1
  for (let i = 0; i < want; i++) {
    const item = data.itemsByName[SPECIES[i % SPECIES.length] + '_spawn_egg'].id
    c.write('set_creative_slot', { slot: 36, item: { present: true, itemId: item, itemCount: 1 } })
    const x = Math.floor(centre.x) - 4 + (i % 9)
    const z = Math.floor(centre.z) - 4 + (Math.floor(i / 9) % 9)
    c.write('block_place', { hand: 0, location: { x, y: ground, z }, direction: 1, cursorX: 0.5, cursorY: 1, cursorZ: 0.5, insideBlock: false, sequence: i + 1 })
    await sleep(EGG_GAP_MS)
  }
  await sleep(1000)
  console.log('spawned=' + spawned)
  await sleep(parseInt(stayArg, 10) * 1000)
  console.log('done mobs=' + visibleMobs())
  process.exit(0)
}

run()
