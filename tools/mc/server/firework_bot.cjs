'use strict'
// Firework rockets: set off on a block, bursting under a ceiling, from a crossbow (also multishot), from a dispenser and as the
// push of a glide with an elytra. Prints one fact line per observation. usage: firework_bot.cjs <host> <port> run
const kit = require('./record_kit.cjs')

const { k, HOTBAR } = kit
const [host, port] = process.argv.slice(2)
const Y = 150
const CHEST = 6
const OFFHAND = 45
// First hotbar slot in the window of a dispenser.
const DISPENSER_HOTBAR = 36
const ENTITY_ACTION_GLIDE = 8
const GLIDE_Y = 230

const { bot, serverTicks, command, beside, settle, leave } = kit.connect(host, port, 'Rocketeer', Y)
const rockets = []
const events = []
let health = 20
const self = {}
bot.c.on('spawn_entity', (d) => { const e = bot.entities.get(d.entityId); if (e.type === 'firework_rocket') { rockets.push(e); e.start = { x: d.x, y: d.y, z: d.z }; e.speed = Math.hypot(d.velocity.x, d.velocity.y, d.velocity.z) / 8000; e.top = e.y } })
bot.c.on('entity_status', (d) => events.push(d))
bot.c.on('update_health', (d) => { health = d.health })
bot.c.on('entity_metadata', (d) => { if (d.entityId === bot.eid) for (const m of d.metadata) self[m.key] = m.value })

const say = (name, value) => console.log(name + ' ' + value)
const rocketTag = (flight, stars) => {
  const star = { Type: { type: 'byte', value: 0 }, Colors: { type: 'intArray', value: [11743532] } }
  const value = { Flight: { type: 'byte', value: flight } }
  if (stars) value.Explosions = { type: 'list', value: { type: 'compound', value: Array(stars).fill(star) } }
  return { type: 'compound', name: '', value: { Fireworks: { type: 'compound', value } } }
}
const multishot = { type: 'compound', name: '', value: { Enchantments: { type: 'list', value: { type: 'compound', value: [{ id: { type: 'string', value: 'minecraft:multishot' }, lvl: { type: 'short', value: 1 } }] } } } }

async function give (slot, name, count, tag) {
  await command('/gamemode creative Rocketeer')
  const item = name ? { present: true, itemId: k.data.itemsByName[name].id, itemCount: count, nbtData: tag } : { present: false }
  bot.c.write('set_creative_slot', { slot, item })
  await k.sleep(300)
}
const held = (slot) => bot.inventory[slot]
const countOf = (slot) => held(slot) && held(slot).present ? held(slot).itemCount : 0
const damageOf = (slot) => { const nbt = held(slot) && held(slot).nbtData; return nbt && nbt.value.Damage ? nbt.value.Damage.value : 0 }

const clickTop = (x) => bot.c.write('block_place', { hand: 0, location: { x, y: Y - 1, z: 0 }, direction: 1, cursorX: 0.5, cursorY: 1, cursorZ: 0.5, insideBlock: false, sequence: 2 })

// Waits for `n` new rockets and follows how high each gets.
async function launched (n, act) {
  const from = rockets.length
  act()
  await k.until(() => rockets.length >= from + n, 20000)
  await k.sleep(200)
  return rockets.slice(from)
}

async function gone (list) {
  await k.until(() => { for (const e of list) e.top = Math.max(e.top, e.y); return list.every((e) => !e.alive) }, 60000)
}

const burst = (e) => events.some((d) => d.entityId === e.eid && d.entityStatus === 17)

async function climbing (flight, x) {
  await beside(x + 0.5)
  await give(HOTBAR, 'firework_rocket', 3, rocketTag(flight, 0))
  await command('/gamemode survival Rocketeer')
  const [e] = await launched(1, () => clickTop(x))
  if (!e) return say('climb' + flight, 'none')
  say('climb' + flight + '.start', `${(e.start.x - x).toFixed(1)} ${(e.start.y - Y).toFixed(1)} ${e.start.z.toFixed(1)}`)
  say('climb' + flight + '.item', e.meta[8] ? k.itemName(e.meta[8]) : 'none')
  await gone([e])
  say('climb' + flight + '.burst', burst(e))
  say('climb' + flight + '.left', countOf(HOTBAR))
  say('climb' + flight + '.high', e.top - Y > 25)
}

async function ceiling () {
  const x = 12
  await command(`/setblock ${x} ${Y + 1} 0 minecraft:stone`)
  await command(`/summon cow ${x + 0.5} ${Y} 2.5 {NoAI:1b,Silent:1b}`, 800)
  await beside(x + 0.5, -1.5)
  await give(HOTBAR, 'firework_rocket', 1, rocketTag(1, 1))
  await command('/gamemode survival Rocketeer', 600)
  const cow = k.of(bot, 'cow')[0]
  const [e] = await launched(1, () => clickTop(x))
  if (!e) return say('blast', 'none')
  await gone([e])
  await serverTicks(20)
  say('blast.burst', burst(e))
  say('blast.player', health.toFixed(0))
  say('blast.cow', cow && cow.meta[9] !== undefined ? cow.meta[9].toFixed(0) : 'unchanged')
}

async function crossbow (name, tag, x) {
  await beside(x + 0.5)
  await give(HOTBAR, 'crossbow', 1, tag)
  await give(OFFHAND, 'firework_rocket', 5, rocketTag(1, 0))
  await command('/gamemode survival Rocketeer')
  k.look(bot, 0, -60)
  await k.sleep(200)
  k.useItem(bot)
  // The clock arrives every 20 ticks and may be that stale; a charge needs 25.
  await serverTicks(60)
  bot.c.write('block_dig', { status: 5, location: { x: 0, y: 0, z: 0 }, face: 0, sequence: 0 })
  await k.until(() => countOf(OFFHAND) === 4, 20000)
  say(name + '.loaded', countOf(OFFHAND))
  const shot = await launched(name === 'multi' ? 3 : 1, () => k.useItem(bot))
  await k.sleep(500)
  say(name + '.rockets', shot.length)
  for (const e of shot) say(name + '.shot', `angled=${e.meta[10] === true} speed=${e.speed.toFixed(1)}`)
  say(name + '.wear', damageOf(HOTBAR))
  await gone(shot)
  await give(OFFHAND, null)
}

async function dispenser () {
  const x = 30
  await command(`/setblock ${x} ${Y} 0 minecraft:dispenser[facing=up]`, 600)
  await beside(x + 0.5)
  await give(HOTBAR, 'firework_rocket', 2, rocketTag(1, 0))
  bot.window = null
  clickTop(x)
  bot.c.write('block_place', { hand: 0, location: { x, y: Y, z: 0 }, direction: 2, cursorX: 0.5, cursorY: 0.5, cursorZ: 0, insideBlock: false, sequence: 3 })
  await k.until(() => bot.window && bot.window.items.length, 20000)
  if (!bot.window) return say('dispenser', 'shut')
  bot.c.write('window_click', { windowId: bot.window.id, stateId: bot.window.state, slot: DISPENSER_HOTBAR, mouseButton: 0, mode: 1, changedSlots: [], cursorItem: { present: false } })
  await k.sleep(600)
  bot.c.write('close_window', { windowId: bot.window.id })
  const [e] = await launched(1, () => command(`/setblock ${x + 1} ${Y} 0 minecraft:redstone_block`))
  if (!e) return say('dispenser', 'none')
  say('dispenser.start', `${(e.start.x - x).toFixed(1)} ${(e.start.y - Y).toFixed(1)} ${e.start.z.toFixed(1)}`)
  say('dispenser.shot', `angled=${e.meta[10] === true} speed=${e.speed.toFixed(1)}`)
  await gone([e])
}

// The client flies itself: it keeps telling the server where it has sunk to.
function sink () {
  const at = { x: bot.pos.x, y: bot.pos.y, z: bot.pos.z, onGround: false }
  const timer = setInterval(() => {
    if (!at.onGround) at.y -= 0.3
    bot.c.write('position', { ...at })
  }, 50)
  return { land: () => { at.onGround = true }, stop: () => clearInterval(timer) }
}

const gliding = () => ((self[0] || 0) & 128) !== 0

async function glide () {
  await give(HOTBAR, 'firework_rocket', 3, rocketTag(1, 0))
  await give(CHEST, 'elytra', 1, { type: 'compound', name: '', value: {} })
  await command(`/tp Rocketeer 40.5 ${GLIDE_Y} 0.5`, 1500)
  await command('/gamemode survival Rocketeer', 100)
  const flight = sink()
  await k.sleep(300)
  bot.c.write('entity_action', { entityId: bot.eid, actionId: ENTITY_ACTION_GLIDE, jumpBoost: 0 })
  await k.until(gliding, 10000)
  // The pose follows the flag by a tick.
  await serverTicks(20)
  say('glide.flag', gliding())
  say('glide.pose', self[6])
  const [e] = await launched(1, () => k.useItem(bot))
  if (e) {
    say('glide.attached', e.meta[9] === bot.eid + 1 || e.meta[9] === bot.eid)
    await gone([e])
    say('glide.burst', burst(e))
  } else say('glide.attached', 'none')
  say('glide.left', countOf(HOTBAR))
  await serverTicks(30)
  say('glide.worn', damageOf(CHEST) >= 2)
  flight.land()
  await k.until(() => !gliding(), 10000)
  say('glide.landed', !gliding())
  flight.stop()
}

kit.run(async () => {
  await settle(0.5)
  await command('/gamerule doMobSpawning false')
  await command('/gamerule naturalRegeneration false')
  await command(`/fill -2 ${Y - 1} -6 46 ${Y - 1} 6 minecraft:stone`, 800)
  await command('/kill @e[type=!player]', 800)
  await climbing(1, 2)
  await climbing(3, 6)
  await ceiling()
  await command('/gamemode creative Rocketeer')
  await crossbow('bow', undefined, 18)
  await crossbow('multi', multishot, 24)
  await dispenser()
  await glide()
  leave()
})
