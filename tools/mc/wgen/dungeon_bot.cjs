// SPDX-License-Identifier: MPL-2.0
// What a 1.20.1 client finds at a generated position: the block, the mob of a spawner there and whether that spawner
// brings one forth while the player stands beside it.
// usage: dungeon_bot.cjs <host> <port> <dimension> <x> <y> <z> -> one JSON line {block, mob, spawned}
'use strict'
const { sleep } = require('../server/box_api.cjs')
const { startBot } = require('../server/box_wire763.cjs')
const { container, entry } = require('./chunk_read.cjs')
const path = require('path')
const data = require(path.join(process.env.MCBOT_MODULES || '/root/firn/tools/mcserver/node_modules', 'minecraft-data'))('1.20.1')

const [DIMENSION, X, Y, Z] = [process.argv[4], ...process.argv.slice(5, 8).map(Number)]
// Section count and lowest y of the chunk data per dimension.
const LAYOUT = { overworld: { sections: 24, minY: -64 }, the_nether: { sections: 16, minY: 0 } }[DIMENSION]
const CHUNK_WAIT_SECONDS = 600
const SPAWN_WAIT_SECONDS = Number(process.env.SPAWN_WAIT_SECONDS ?? 90)
const SPAWN_RADIUS = 10

function blockName(chunk) {
  const buf = chunk.chunkData
  const at = { p: 0 }
  const index = ((Y - LAYOUT.minY) & 15) * 256 + (Z & 15) * 16 + (X & 15)
  for (let section = 0; section < LAYOUT.sections; section++) {
    at.p += 2
    const blocks = container(buf, at, 8)
    container(buf, at, 3)
    if (section === (Y - LAYOUT.minY) >> 4) return data.blocksByStateId[entry(blocks, index)].name
  }
  return null
}

function spawnerMob(chunk) {
  const found = chunk.blockEntities.find((e) => e.x === (X & 15) && e.y === Y && e.z === (Z & 15))
  const id = found?.nbtData?.value?.SpawnData?.value?.entity?.value?.id?.value
  return id ? id.replace('minecraft:', '') : null
}

const near = (e) => Math.abs(e.x - X) <= SPAWN_RADIUS && Math.abs(e.y - Y) <= SPAWN_RADIUS && Math.abs(e.z - Z) <= SPAWN_RADIUS

async function main() {
  let dimension = 'overworld'
  let chunk = null
  const seen = []
  const bot = await startBot('BoxBot', (client) => {
    client.on('respawn', (p) => { dimension = p.worldName.replace('minecraft:', '') })
    client.on('map_chunk', (p) => { if (dimension === DIMENSION && p.x === X >> 4 && p.z === Z >> 4) chunk = p })
    client.on('spawn_entity', (e) => { if (dimension === DIMENSION && near(e)) seen.push(data.entities[e.type].name) })
  })
  bot.wire.command('gamerule doMobSpawning false')
  bot.pos = { x: X + 2.5, y: Y + 1, z: Z + 0.5 }
  bot.wire.command(`execute in minecraft:${DIMENSION} run tp @s ${bot.pos.x} ${bot.pos.y} ${bot.pos.z}`)
  for (let i = 0; i < CHUNK_WAIT_SECONDS * 10 && !chunk; i++) await sleep(100)
  if (!chunk) throw new Error(`chunk of ${X} ${Z} did not arrive; ${bot.w.errors.join('; ')}`)
  const mob = spawnerMob(chunk)
  for (let i = 0; i < SPAWN_WAIT_SECONDS * 10 && mob && !seen.includes(mob); i++) await sleep(100)
  const out = { block: blockName(chunk), mob, spawned: mob !== null && seen.includes(mob) }
  process.stdout.write(JSON.stringify(out) + '\n', () => process.exit(0))
}

main().catch((e) => { console.error(String(e.stack || e)); process.exit(1) })
