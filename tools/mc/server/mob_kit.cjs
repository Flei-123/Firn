'use strict'
// Shared half of the mob scenarios: one op bot, a tracker of every entity the server shows it, and the actions a scenario uses.
const path = require('path')
const root = process.env.MCBOT_MODULES || '/root/firn/tools/mcserver/node_modules'
const mc = require(path.join(root, 'minecraft-protocol'))

const VERSION = '1.20.1'
// `wool` means something on a sheep only: colour and the shorn bit.
const KEY = { flags: 0, item: 8, health: 9, baby: 16, size: 16, wool: 17 }
const FLAG_ON_FIRE = 1
const TICK_MS = 50
const TICKS_PER_BEAT = 20

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))
const signed64 = ([high, low]) => Number(BigInt.asIntN(64, (BigInt(high) << 32n) | BigInt(low >>> 0)))

function tracker(client, data, state) {
  const entities = new Map()
  const events = []
  // Server ticks, interpolated between the time packets that come every 20 of them.
  const now = () => state.age + Math.min(TICKS_PER_BEAT, Math.floor((Date.now() - state.ageAt) / TICK_MS))
  const push = (kind, id, value) => events.push({ kind, id, value, tick: now() })
  const move = (e, d) => { e.x += d.dX / 4096; e.y += d.dY / 4096; e.z += d.dZ / 4096 }
  const meta = (e, m) => {
    if (m.key === KEY.health) { push('health', e.id, m.value); e.health = m.value }
    else if (m.key === KEY.baby && m.value === true) e.baby = true
    // The same index holds the size of a slime.
    else if (m.key === KEY.size && typeof m.value === 'number') e.size = m.value
    else if (m.key === KEY.wool && typeof m.value === 'number') e.wool = m.value
    else if (m.key === KEY.item && m.value && m.value.present && !e.item) {
      e.item = { name: data.items[m.value.itemId].name, count: m.value.itemCount }
      push('item', e.id, { ...e.item, x: e.x, z: e.z })
    } else if (m.key === KEY.flags && typeof m.value === 'number') {
      const burning = (m.value & FLAG_ON_FIRE) !== 0
      if (burning !== !!e.burning) push('burning', e.id, burning)
      e.burning = burning
    }
  }
  const on = {
    update_time: (d) => { state.age = signed64(d.age); state.ageAt = Date.now() },
    update_health: (d) => push('own_health', state.me, d.health),
    spawn_entity: (d) => {
      if (entities.has(d.entityId)) return Object.assign(entities.get(d.entityId), { x: d.x, y: d.y, z: d.z, gone: false })
      entities.set(d.entityId, { id: d.entityId, type: d.type, x: d.x, y: d.y, z: d.z, born: now(), bornX: d.x, bornZ: d.z, gone: false })
    },
    spawn_entity_experience_orb: (d) => push('orb', d.entityId, d.count),
    entity_metadata: (d) => {
      const e = entities.get(d.entityId)
      if (!e) return
      for (const m of d.metadata) meta(e, m)
    },
    // like a real client: a new level starts without the old one's entities
    respawn: () => { for (const e of entities.values()) e.gone = true },
    entity_status: (d) => push('status', d.entityId, d.entityStatus),
    explosion: (d) => push('explosion', 0, { blocks: d.affectedBlockOffsets.length }),
    collect: (d) => push('collect', d.collectedEntityId, d.collectorEntityId),
    entity_velocity: (d) => push('velocity', d.entityId, d.velocity || { x: d.velocityX, y: d.velocityY, z: d.velocityZ }),
    entity_destroy: (d) => { for (const id of d.entityIds) { const e = entities.get(id); if (e) e.gone = true } },
    rel_entity_move: (d) => { const e = entities.get(d.entityId); if (e) move(e, d) },
    entity_move_look: (d) => { const e = entities.get(d.entityId); if (e) move(e, d) },
    entity_teleport: (d) => { const e = entities.get(d.entityId); if (e) Object.assign(e, { x: d.x, y: d.y, z: d.z }) },
  }
  client.on('packet', (d, info) => { if (info.state === 'play' && on[info.name]) on[info.name](d) })
  return { entities, events, now }
}

function api(client, data, state, seen) {
  const bot = {
    sleep,
    client,
    data,
    state,
    ...seen,
    async cmd(text, after = 150) { client.chat('/' + text); await sleep(after) },
    async ticks(count) {
      const until = seen.now() + count
      while (seen.now() < until) await sleep(TICK_MS)
    },
    // Polls until `test` is truthy or `limit` server ticks passed; answers what it returned.
    async until(test, limit) {
      const end = seen.now() + limit
      for (;;) {
        const got = test()
        if (got || seen.now() >= end) return got
        await sleep(TICK_MS)
      }
    },
    since: (mark, kind, id) => seen.events.slice(mark).filter((e) => e.kind === kind && (id === undefined || e.id === id)),
    mark: () => seen.events.length,
    of(species) {
      const type = data.entitiesByName[species].id
      return [...seen.entities.values()].filter((e) => e.type === type)
    },
    async summon(species, x, y, z) {
      const known = new Set(bot.of(species).map((e) => e.id))
      client.chat(`/summon minecraft:${species} ${x.toFixed(1)} ${y.toFixed(1)} ${z.toFixed(1)}`)
      const fresh = await bot.until(() => bot.of(species).find((e) => !known.has(e.id)), 60)
      if (!fresh) throw new Error(`no ${species} appeared at ${x} ${y} ${z}`)
      return fresh
    },
    async stand(x, y, z, yaw = 0, onGround = true) {
      state.pos = { x, y, z }
      client.write('position_look', { x, y, z, yaw, pitch: 0, onGround })
      await sleep(TICK_MS)
    },
    // Jumps in the server's eyes: teleport by command, then confirm the spot.
    async goto(x, z) {
      await bot.cmd(`tp MobBot ${x.toFixed(1)} ${state.ground} ${z.toFixed(1)}`, 400)
      await bot.stand(x, state.ground, z)
    },
    async hold(item) {
      client.write('set_creative_slot', { slot: 36, item: item ? { present: true, itemId: data.itemsByName[item].id, itemCount: 1 } : { present: false } })
      client.write('held_item_slot', { slotId: 0 })
      await sleep(150)
    },
    swing: () => client.write('arm_animation', { hand: 0 }),
    attack: (e) => client.write('use_entity', { target: e.id, mouse: 1, sneaking: false }),
    interact: (e) => client.write('use_entity', { target: e.id, mouse: 0, hand: 0, sneaking: false }),
    sprint: (on) => client.write('entity_action', { entityId: state.me, actionId: on ? 3 : 4, jumpBoost: 0 }),
    dead: (e) => e.gone || e.health === 0,
    // Hits until the mob is gone, walking after it.
    async kill(e) {
      for (let i = 0; i < 8 && !bot.dead(e); i++) {
        await bot.stand(e.x - 1.5, state.ground, e.z, -90)
        bot.attack(e)
        await bot.ticks(13)
      }
      return bot.dead(e)
    },
  }
  return bot
}

// Joins, waits to be op, runs `scenario` and prints what it returns as JSON.
function run(scenario, limitMs) {
  const [host, port] = process.argv.slice(2)
  const data = require(path.join(root, 'minecraft-data'))(VERSION)
  const state = { age: 0, ageAt: Date.now(), me: 0, pos: null, ground: 0 }
  const out = { errors: [], facts: {} }
  const client = mc.createClient({ host, port: parseInt(port, 10), username: 'MobBot', auth: 'offline', version: VERSION, hideErrors: true })
  const seen = tracker(client, data, state)
  let started = false
  let done = false
  const finish = () => {
    if (done) return
    done = true
    console.log(JSON.stringify(out))
    try { client.end('bye') } catch (e) { out.errors.push(String(e.message)) }
    setTimeout(() => process.exit(0), 300)
  }
  client.on('error', (e) => out.errors.push(String(e.message)))
  client.on('kick_disconnect', (p) => { out.errors.push('kicked ' + p.reason); finish() })
  client.on('login', (d) => { state.me = d.entityId })
  client.on('position', (d) => {
    client.write('teleport_confirm', { teleportId: d.teleportId })
    state.pos = { x: d.x, y: d.y, z: d.z }
    client.write('position_look', { x: d.x, y: d.y, z: d.z, yaw: 0, pitch: 0, onGround: true })
    if (started) return
    started = true
    state.ground = Math.floor(d.y)
    setTimeout(async () => {
      try { await scenario(api(client, data, state, seen), out.facts) } catch (e) { out.errors.push(String(e.stack)) }
      finish()
    }, 5000)
  })
  setTimeout(() => { out.errors.push('time limit'); finish() }, limitMs)
}

module.exports = { run, sleep }
