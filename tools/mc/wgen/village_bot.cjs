// SPDX-License-Identifier: MPL-2.0
// What a 1.20.1 client gets of a village: the block states and block entities of the chunks around VILLAGE_AT="cx cz", and the
// content of the first chests in them and who lives there. usage: village_bot.cjs <host> <port>
'use strict'
const { sleep } = require('../server/box_api.cjs')
const { startBot } = require('../server/box_wire763.cjs')
const { container, entry } = require('./chunk_read.cjs')
const path = require('path')
const data = require(path.join(process.env.MCBOT_MODULES || '/root/firn/tools/mcserver/node_modules', 'minecraft-data'))('1.20.1')

const [CX, CZ] = (process.env.VILLAGE_AT || '-13 -29').split(' ').map(Number)
const RADIUS = 2
const MAX_CHESTS = 4
const SECTIONS = 24
const MIN_Y = -64
const VIEW_Y = 200
const CHUNK_WAIT_SECONDS = 900
const RESIDENTS = ['villager', 'iron_golem']

function decode(packet) {
  const buf = packet.chunkData
  const at = { p: 0 }
  const states = new Uint16Array(SECTIONS * 4096)
  for (let sec = 0; sec < SECTIONS; sec++) {
    at.p += 2
    const blocks = container(buf, at, 8)
    container(buf, at, 3)
    for (let i = 0; i < 4096; i++) states[sec * 4096 + i] = entry(blocks, i)
  }
  return states
}

const inTarget = (x, z) => Math.abs(x - CX) <= RADIUS && Math.abs(z - CZ) <= RADIUS

function chestPositions(chunks) {
  const out = []
  for (const [key, chunk] of chunks) {
    const [cx, cz] = key.split(',').map(Number)
    chunk.states.forEach((id, i) => {
      if (data.blocksByStateId[id].name !== 'chest') return
      out.push({ x: cx * 16 + (i & 15), y: MIN_Y + (i >> 8), z: cz * 16 + ((i >> 4) & 15) })
    })
  }
  return out.sort((a, b) => a.x - b.x || a.z - b.z || a.y - b.y)
}

async function teleport(bot, x, y, z) {
  bot.pos = { x, y, z }
  bot.wire.command(`tp @s ${x} ${y} ${z}`)
  await sleep(1500)
}

async function openChest(bot, at, sequence) {
  await teleport(bot, at.x + 0.5, at.y + 1, at.z + 0.5)
  bot.wire.use(at, 1, sequence)
  for (let i = 0; i < 100 && !bot.w.open; i++) await sleep(50)
  await sleep(500)
  const slots = bot.w.open ? bot.w.slots.slice(0, 27) : null
  if (bot.w.open) bot.wire.closeWindow(bot.w.id)
  bot.w.open = null
  bot.w.id = 0
  await sleep(300)
  return slots
}

async function main() {
  const chunks = new Map()
  const seen = []
  const residents = new Map()
  // A retry joins where the last attempt stood, so the village can already arrive with the login.
  const bot = await startBot('BoxBot', (client) => {
    client.on('position', (p) => seen.push(`position ${p.x} ${p.y} ${p.z}`))
    client.on('system_chat', (p) => seen.push(`chat ${p.content}`))
    client.on('spawn_entity', (e) => {
      const kind = data.entities[e.type].name
      if (RESIDENTS.includes(kind) && inTarget(Math.floor(e.x / 16), Math.floor(e.z / 16))) residents.set(e.entityId, kind)
    })
    client.on('map_chunk', (p) => {
      seen.push(`chunk ${p.x},${p.z}`)
      if (!inTarget(p.x, p.z)) return
      const entities = p.blockEntities.map((e) => `${p.x * 16 + e.x},${e.y},${p.z * 16 + e.z}:${e.type}`).sort()
      chunks.set(`${p.x},${p.z}`, { states: decode(p), entities })
    })
  })
  bot.wire.command('gamerule randomTickSpeed 0')
  bot.wire.command('gamerule doMobSpawning false')
  await teleport(bot, CX * 16 + 8, VIEW_Y, CZ * 16 + 8)
  const wanted = (2 * RADIUS + 1) ** 2
  for (let i = 0; i < CHUNK_WAIT_SECONDS * 10 && chunks.size < wanted; i++) await sleep(100)
  if (chunks.size < wanted) throw new Error(`only ${chunks.size} of ${wanted} chunks arrived; ${bot.w.errors.join('; ')}\n${seen.slice(-12).join('\n')}`)
  const chests = {}
  let sequence = 0
  for (const at of chestPositions(chunks).slice(0, MAX_CHESTS)) chests[`${at.x},${at.y},${at.z}`] = await openChest(bot, at, ++sequence)
  const out = {}
  for (const [key, c] of chunks) out[key] = { states: Buffer.from(c.states.buffer).toString('base64'), entities: c.entities }
  process.stdout.write(JSON.stringify({ chunks: out, chests, residents: [...residents.values()].sort() }), () => process.exit(0))
}

main().catch((e) => { console.error(String(e.stack || e)); process.exit(1) })
