// SPDX-License-Identifier: MPL-2.0
// Joins a 1.20.1 server as an operator, visits each target and dumps the block states of the chunks around it.
// Usage: node border_bot.cjs <host> <port> <out.bin> <radius> <cx:cz>...
'use strict'
const fs = require('fs')
const path = require('path')
const root = process.env.MCBOT_MODULES || '/root/firn/tools/mcserver/node_modules'
const mc = require(path.join(root, 'minecraft-protocol'))
const { container, entry } = require('../chunk_read.cjs')

const SECTIONS = 24
const SECTION_BLOCKS = 4096
// Long enough for water (5 ticks a step) and lava (30) to finish flowing on both servers.
const SETTLE_TICKS = 600
const TIMEOUT_MS = parseInt(process.env.BORDER_TIMEOUT_MS || '240000', 10)

const [host, port, outPath, radiusArg, ...targetArgs] = process.argv.slice(2)
const radius = parseInt(radiusArg, 10)
const targets = targetArgs.map((t) => t.split(':').map(Number))
const chunks = new Map()
const done = []
let current = -1
let settle = 0

const key = (x, z) => `${x},${z}`

function decode(data) {
  const out = new Uint16Array(SECTIONS * SECTION_BLOCKS)
  const o = { p: 0 }
  for (let sec = 0; sec < SECTIONS; sec++) {
    o.p += 2
    const blocks = container(data, o, 8)
    container(data, o, 3)
    for (let i = 0; i < SECTION_BLOCKS; i++) out[sec * SECTION_BLOCKS + i] = entry(blocks, i)
  }
  return out
}

function apply(sectionX, sectionY, sectionZ, local, state) {
  const chunk = chunks.get(key(sectionX, sectionZ))
  if (!chunk) return
  const x = (local >> 8) & 15
  const z = (local >> 4) & 15
  const y = local & 15
  chunk[(sectionY + 4) * SECTION_BLOCKS + y * 256 + z * 16 + x] = state
}

function wanted() {
  const [tx, tz] = targets[current]
  const list = []
  for (let z = tz - radius; z <= tz + radius; z++) {
    for (let x = tx - radius; x <= tx + radius; x++) list.push([x, z])
  }
  return list
}

const client = mc.createClient({ host, port: parseInt(port, 10), username: 'BorderBot', version: '1.20.1', auth: 'offline' })
const command = (text) => client.write('chat_command', { command: text, timestamp: BigInt(Date.now()), salt: 0n, argumentSignatures: [], messageCount: 0, acknowledged: Buffer.alloc(3) })

function next() {
  current++
  if (current >= targets.length) return finish()
  settle = 0
  const [x, z] = targets[current]
  command(`tp @s ${x * 16 + 8} 250 ${z * 16 + 8}`)
}

function finish() {
  const parts = []
  for (const [x, z, blocks] of done) {
    const head = Buffer.alloc(8)
    head.writeInt32LE(x, 0)
    head.writeInt32LE(z, 4)
    parts.push(head, Buffer.from(blocks.buffer))
  }
  fs.writeFileSync(outPath, Buffer.concat(parts))
  console.error(`dumped ${done.length} chunks`)
  client.end('bye')
  setTimeout(() => process.exit(0), 200)
}

client.on('login', () => setTimeout(() => {
  command('gamemode spectator')
  command('gamerule randomTickSpeed 0')
  next()
}, 1000))
// Vanilla moves the chunk view only once the client reports the new position, not on the confirmation alone.
client.on('position', (p) => {
  client.write('teleport_confirm', { teleportId: p.teleportId })
  client.write('position', { x: p.x, y: p.y, z: p.z, onGround: false })
})
client.on('map_chunk', (p) => chunks.set(key(p.x, p.z), decode(p.chunkData)))
client.on('block_change', (p) => {
  const { x, y, z } = p.location
  apply(x >> 4, y >> 4, z >> 4, ((x & 15) << 8) | ((z & 15) << 4) | (y & 15), p.type)
})
client.on('multi_block_change', (p) => {
  const c = p.chunkCoordinates
  for (const record of p.records) apply(c.x, c.y, c.z, Number(record) & 4095, Number(record) >> 12)
})
client.on('update_time', () => {
  if (current < 0 || current >= targets.length) return
  if (!wanted().every(([x, z]) => chunks.has(key(x, z)))) return
  settle += 20
  if (settle < SETTLE_TICKS) return
  for (const [x, z] of wanted()) done.push([x, z, chunks.get(key(x, z))])
  next()
})
client.on('error', (e) => { console.error('error', String(e)); process.exit(1) })
client.on('kick_disconnect', (p) => { console.error('kick', JSON.stringify(p)); process.exit(1) })
setTimeout(() => {
  const missing = current >= 0 && current < targets.length ? wanted().filter(([x, z]) => !chunks.has(key(x, z))).length : '-'
  console.error(`timeout at target ${current}, missing ${missing} of ${chunks.size} received`)
  process.exit(2)
}, TIMEOUT_MS)
