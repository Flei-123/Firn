'use strict'
// Runs /summon cases and prints one fact line each; summon_run.sh compares vanilla and Firn. usage: summon_bot.cjs <host> <port>
// SUMMON_NEG=1 gives the plain TNT a fuse, so its fact line must differ.
const path = require('path')
const root = process.env.MCBOT_MODULES || '/root/firn/tools/mcserver/node_modules'
const mc = require(path.join(root, 'minecraft-protocol'))
const data = require(path.join(root, 'minecraft-data'))('1.20.1')

const [host, port] = process.argv.slice(2)
const TICKS_QUICK = 10
const TICKS_LONG = 120
const client = mc.createClient({ host, port: Number(port), username: 'Summoner', auth: 'offline', version: '1.20.1', hideErrors: true })
let pos = null
let age = 0
let seen = { spawns: [], explosions: 0, rise: 0 }

client.on('update_time', (d) => { age = Number((BigInt(d.age[0]) << 32n) | BigInt(d.age[1] >>> 0)) })
client.on('position', (d) => { pos = { x: d.x, y: d.y, z: d.z }; client.write('teleport_confirm', { teleportId: d.teleportId }) })
client.on('spawn_entity', (d) => { seen.spawns.push({ id: d.entityId, type: data.entities[d.type].name, y: d.y }) })
client.on('explosion', () => { seen.explosions++ })
// Height gained over the spawn point, from relative moves and absolute teleports alike.
function moved (id, y) {
  const e = seen.spawns.find((s) => s.id === id)
  if (!e) return
  e.now = y(e.now ?? e.y)
  seen.rise = Math.max(seen.rise, e.now - e.y)
}
for (const name of ['rel_entity_move', 'entity_move_look']) {
  client.on(name, (d) => moved(d.entityId, (y) => y + d.dY / 4096))
}
client.on('entity_teleport', (d) => moved(d.entityId, () => d.y))
client.on('end', (reason) => { console.log('disconnected ' + reason); process.exit(1) })

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))

// update_time arrives every 20 ticks, so waits are rounded up to the next second of server time.
async function ticks (n) {
  const until = age + n + 20
  while (age < until) await sleep(50)
}

async function run (command, wait) {
  seen = { spawns: [], explosions: 0, rise: 0 }
  client.chat(command)
  await ticks(wait)
  return seen
}

const types = (s) => s.spawns.map((e) => e.type).filter((t) => t !== 'item').join(',') || 'none'

async function main () {
  while (!pos || !age) await sleep(50)
  await ticks(40)
  client.chat('/gamerule doTileDrops false')
  client.chat('/gamerule mobGriefing false')
  client.chat('/gamerule doMobSpawning false')
  client.chat('/kill @e[type=!player]')
  const fuse = process.env.SUMMON_NEG ? ' {Fuse:100}' : ''
  let s = await run('/summon tnt ~12 ~ ~' + fuse, TICKS_QUICK)
  console.log('plain_tnt exploded_soon=' + (s.explosions > 0))
  s = await run('/summon tnt ~12 ~ ~ {Fuse:60}', TICKS_QUICK)
  const early = s.explosions > 0
  await ticks(TICKS_LONG)
  console.log('fused_tnt exploded_soon=' + early + ' exploded_later=' + (s.explosions > 0))
  s = await run('/summon pig ~ ~ ~4 {Motion:[0.0d,0.8d,0.0d],Health:3.0f}', TICKS_QUICK)
  console.log('motion_pig spawned=' + types(s) + ' rose=' + (s.rise > 0.5))
  s = await run('/summon pig ~ ~ ~4 {Motion:[0.0d,', TICKS_QUICK)
  console.log('broken_nbt spawned=' + types(s))
  process.exit(0)
}
main()
