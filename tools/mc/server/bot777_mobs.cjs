'use strict'
// Protocol 777 smoke of the mobs: summons the species given as arguments, drops a pig to its death and prints the spawn type, the first
// metadata and what happens to the falling pig. `node bot777_mobs.cjs host port species,species,...`
const { connect, varint, readVarint, str, Cur } = require('./wire777.cjs')

const [host, port, list] = process.argv.slice(2)
const ID = { keepAliveIn: 45, keepAliveOut: 28, positionIn: 73, teleportConfirm: 0, tickEnd: 13, chatCommand: 7, spawn: 1, damage: 25, status: 34, metadata: 101 }
const DEATH_STATUS = 3
const spawned = new Map()
const out = { mobs: {}, fall: { damaged: false, died: false, health: [] } }
let origin = null
let ticker = null

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))

function onPlay(id, body) {
  if (id === ID.keepAliveIn) return send(ID.keepAliveOut, body.subarray(0, 8))
  const c = new Cur(body)
  if (id === ID.positionIn) {
    const teleport = c.varint()
    const at = [c.f64(), c.f64(), c.f64()]
    c.at += 24
    const look = body.subarray(c.at, c.at + 8)
    const coords = Buffer.alloc(24)
    at.forEach((v, i) => coords.writeDoubleBE(v, i * 8))
    send(ID.teleportConfirm, Buffer.concat([varint(teleport), coords, look]))
    if (origin) return
    origin = at
    ticker = setInterval(() => send(ID.tickEnd, Buffer.alloc(0)), 50)
    run()
  } else if (id === ID.spawn) {
    const eid = c.varint()
    c.at += 16
    const type = c.varint()
    spawned.set(eid, { type, x: body.readDoubleBE(c.at), z: body.readDoubleBE(c.at + 16), meta: null, events: [] })
  } else if (id === ID.metadata) {
    const eid = c.varint()
    const mob = spawned.get(eid)
    if (!mob) return
    if (!mob.meta) mob.meta = body.subarray(c.at).toString('hex')
    mob.events.push({ meta: body.subarray(c.at).toString('hex') })
  } else if (id === ID.damage) {
    const mob = spawned.get(c.varint())
    if (mob) mob.events.push({ damage: true })
  } else if (id === ID.status) {
    const mob = spawned.get(c.i32())
    if (mob) mob.events.push({ status: c.u8() })
  }
}

async function summon(species, dy) {
  const known = new Set(spawned.keys())
  const [x, y, z] = origin
  send(ID.chatCommand, str(`summon minecraft:${species} ${(x + 3).toFixed(1)} ${(y + dy).toFixed(1)} ${z.toFixed(1)}`))
  await sleep(1500)
  // By place: mobs that spawn on their own appear in the same window (26.3 names the spawning rule differently).
  const there = (mob) => Math.abs(mob.x - (x + 3)) < 0.5 && Math.abs(mob.z - z) < 0.5
  return [...spawned.entries()].find(([eid, mob]) => !known.has(eid) && there(mob))
}

async function run() {
  await sleep(4000)
  send(ID.chatCommand, str('gamerule doMobSpawning false'))
  send(ID.chatCommand, str('time set midnight'))
  await sleep(500)
  for (const species of list.split(',')) {
    const found = await summon(species, 0)
    out.mobs[species] = found ? { type: found[1].type, meta: found[1].meta } : null
  }
  const faller = await summon('pig', 30)
  await sleep(4000)
  if (faller) {
    const events = faller[1].events
    out.fall.damaged = events.some((e) => e.damage)
    out.fall.died = events.some((e) => e.status === DEATH_STATUS)
    out.fall.health = events.filter((e) => e.meta).map((e) => e.meta)
  }
  console.log(JSON.stringify(out))
  clearInterval(ticker)
  link.close()
  process.exit(0)
}

const link = connect({ host, port: parseInt(port, 10), name: 'MobBot', onPlay, onClose: () => process.exit(1) })
const send = link.send
setTimeout(() => { console.log(JSON.stringify(out)); process.exit(1) }, 90000)
