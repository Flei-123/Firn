'use strict'
// Shared half of the vitals scenarios: connects, offers the actions a scenario uses and records what the server says about the bot itself.
const path = require('path')
const root = process.env.MCBOT_MODULES || '/root/firn/tools/mcserver/node_modules'
const mc = require(path.join(root, 'minecraft-protocol'))

const NAME = 'VitBot'
const JOIN_SETTLE_MS = 4000

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))

function translateKey(component) {
  try {
    return JSON.parse(component).translate || ''
  } catch (e) {
    return ''
  }
}

function damageNames(codec) {
  const names = {}
  const reg = codec && codec.value && codec.value['minecraft:damage_type']
  if (!reg) return names
  for (const e of reg.value.value.value.value) names[e.id.value] = e.name.value.replace('minecraft:', '')
  return names
}

function recorder(client, data, res) {
  let me = null
  let types = {}
  let soundNames = data.sounds
  const rec = (k, v) => { if (res.current) res.current.events.push({ k, t: Date.now() - res.t0, ...v }) }
  const on = {
    login: (d) => { me = d.entityId; types = damageNames(d.dimensionCodec) },
    update_health: (d) => rec('health', { health: d.health, food: d.food, saturation: d.foodSaturation }),
    experience: (d) => rec('xp', { level: d.level, bar: d.experienceBar, total: d.totalExperience }),
    damage_event: (d) => { if (d.entityId === me) rec('damage', { type: types[d.sourceTypeId] || d.sourceTypeId, cause: d.sourceCauseId ? 1 : 0 }) },
    hurt_animation: (d) => { if (d.entityId === me) rec('hurt', { yaw: d.yaw }) },
    entity_velocity: (d) => { if (d.entityId === me) rec('velocity', d.velocity) },
    entity_status: (d) => { if (d.entityId === me && (d.entityStatus === 3 || d.entityStatus === 9)) rec('status', { status: d.entityStatus }) },
    death_combat_event: (d) => rec('death', { key: translateKey(d.message) }),
    system_chat: (d) => {
      const key = translateKey(d.content)
      if (key.startsWith('death.')) rec('deathchat', { key })
      else if (res.chatLog) res.chatLog.push(d.content)
    },
    respawn: () => rec('respawn', {}),
    entity_effect: (d) => { if (d.entityId === me) rec('effect', { id: d.effectId, amplifier: d.amplifier, duration: d.duration, flags: d.hideParticles }) },
    remove_entity_effect: (d) => { if (d.entityId === me) rec('effectEnd', { id: d.effectId }) },
    // Modifier order and ids are the server's business; the resulting walking speed is what a player feels.
    entity_update_attributes: (d) => {
      if (d.entityId !== me || !res.watchSpeed) return
      for (const p of d.properties) if ((p.name || p.key) === 'minecraft:generic.movement_speed') {
        const speed = p.modifiers.reduce((v, m) => v * (1 + m.amount), p.value)
        rec('speed', { speed: Math.round(speed * 1e5) / 1e5 })
      }
    },
    game_state_change: (d) => rec('state', { reason: d.reason, value: d.gameMode }),
    entity_metadata: (d) => {
      if (d.entityId !== me) return
      // A reset is about the respawn; how far the breath had recovered by then is timing.
      for (const m of d.metadata) if (m.key === 1 && res.current && res.current.name !== 'reset') rec('air', { air: m.value })
    },
    // Relative to the bot, which the two servers spawn in different spots.
    block_change: (d) => res.watchBlocks && rec('block', { x: d.location.x - Math.floor(res.pos.x), y: d.location.y - Math.floor(res.pos.y), z: d.location.z - Math.floor(res.pos.z), state: d.type }),
    block_break_animation: (d) => rec('crack', { stage: d.destroyStage }),
    sound_effect: (d) => {
      // soundId is the 0 based registry id, the name table counts from 1.
      const name = d.sound.data ? d.sound.data.soundName : (soundNames[d.sound.soundId + 1] || {}).name
      if (name && name.includes('player')) rec('sound', { name: name.replace('minecraft:', '') })
    },
  }
  client.on('packet', (d, meta) => { if (meta.state === 'play' && on[meta.name]) on[meta.name](d) })
  return () => me
}

function api(client, data, res) {
  let seq = 0
  const at = (x, y, z) => ({ x: res.base.x + x + 0.5, y: res.base.y + y, z: res.base.z + z + 0.5 })
  const block = (x, y, z) => ({ x: res.base.x + x, y: res.base.y + y, z: res.base.z + z })
  const bot = {
    sleep,
    async cmd(text, after = 300) { client.chat('/' + text); await sleep(after) },
    watch(flag, on) { res[flag] = on },
    async mark(name) { res.current = { name, events: [] }; res.sections.push(res.current) },
    async move(x, y, z, onGround = true, after = 100) {
      res.pos = at(x, y, z)
      client.write('position', { ...res.pos, onGround })
      await sleep(after)
    },
    // Moves by a delta from where the bot stands, in packet sized steps of one tick, the way a client walks or falls.
    async travel(dx, dy, dz, { steps = 1, onGround = false, landing = true } = {}) {
      const from = { ...res.pos }
      for (let i = 1; i <= steps; i++) {
        res.pos = { x: from.x + dx * i / steps, y: from.y + dy * i / steps, z: from.z + dz * i / steps }
        client.write('position', { ...res.pos, onGround: i === steps ? landing : onGround })
        await sleep(50)
      }
    },
    async give(slot, item, count = 1) {
      client.write('set_creative_slot', { slot, item: { present: true, itemId: data.itemsByName[item].id, itemCount: count, nbtData: undefined } })
      await sleep(150)
    },
    async held(slot) { client.write('held_item_slot', { slotId: slot }); await sleep(100) },
    async useItem() { client.write('use_item', { hand: 0, sequence: ++seq }); await sleep(50) },
    async releaseItem() { client.write('block_dig', { status: 5, location: { x: 0, y: 0, z: 0 }, face: 0, sequence: ++seq }); await sleep(50) },
    async dig(status, x, y, z, face = 1) { client.write('block_dig', { status, location: block(x, y, z), face, sequence: ++seq }); await sleep(50) },
    async place(x, y, z, face) {
      client.write('block_place', { hand: 0, location: block(x, y, z), direction: face, cursorX: 0.5, cursorY: 0.5, cursorZ: 0.5, insideBlock: false, sequence: ++seq })
      await sleep(150)
    },
    async action(id) { client.write('entity_action', { entityId: res.me(), actionId: id, jumpBoost: 0 }); await sleep(50) },
    async respawn() { client.write('client_command', { actionId: 0 }); await sleep(1500) },
    // A death and respawn is the one reset both servers have: full health, no fire, no air debt.
    async reset() {
      await bot.mark('reset')
      await bot.cmd(`damage ${NAME} 1000 minecraft:generic_kill`, 800)
      await bot.respawn()
      await bot.cmd('gamemode survival')
      await sleep(3500)
    },
  }
  return bot
}

function run(scenario, limitMs) {
  const [host, portArg] = process.argv.slice(2)
  const data = require(path.join(root, 'minecraft-data'))('1.20.1')
  const res = { chatLog: [], sections: [], errors: [], kicked: null, t0: 0, base: null, pos: null }
  const client = mc.createClient({ host, port: parseInt(portArg, 10), username: NAME, auth: 'offline', version: '1.20.1', hideErrors: true })
  let started = false
  let done = false
  const finish = () => {
    if (done) return
    done = true
    console.log(JSON.stringify({ chat: res.chatLog, sections: res.sections, errors: res.errors, kicked: res.kicked }))
    try { client.end('bye') } catch (e) {}
    setTimeout(() => process.exit(0), 300)
  }
  client.on('error', (e) => res.errors.push(String(e.message)))
  client.on('kick_disconnect', (p) => { res.kicked = p.reason; finish() })
  res.me = recorder(client, data, res)
  client.on('position', (d) => {
    client.write('teleport_confirm', { teleportId: d.teleportId })
    const at = (axis, bit) => (d.flags & bit ? res.pos[axis] + d[axis] : d[axis])
    res.pos = { x: at('x', 1), y: at('y', 2), z: at('z', 4) }
    client.write('position_look', { ...res.pos, yaw: 0, pitch: 0, onGround: true })
    if (started) return
    started = true
    setTimeout(async () => {
      res.base = { x: Math.floor(res.pos.x), y: Math.floor(res.pos.y), z: Math.floor(res.pos.z) }
      res.t0 = Date.now()
      try { await scenario(api(client, data, res)) } catch (e) { res.errors.push(String(e.stack)) }
      finish()
    }, JOIN_SETTLE_MS)
  })
  setTimeout(finish, limitMs)
}

module.exports = { run, NAME }
