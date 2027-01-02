'use strict'
// Lead and fence knot cases; prints one fact line each. leash_run.sh compares vanilla and Firn. usage: leash_bot.cjs <host> <port>
const kit = require('./object_kit.cjs')

const [host, port] = process.argv.slice(2)
const w = kit.open(host, port)
const { k, Y, actor, watcher, command, set, clear, give, click, heard, say } = w

const NORTH = 2
const links = new Map()
watcher.c.on('attach_entity', (d) => links.set(d.entityId, d.vehicleId))

const first = (type) => k.of(watcher, type)[0]
// Every lead item that ever appeared: a player close by picks one up before it could be counted on the ground.
const leadsSeen = () => [...watcher.entities.values()].filter((e) => e.type === 'item' && e.meta[8] && k.itemName(e.meta[8]).startsWith('lead')).length
// Only the knot's own sounds: the pig's random calls are noise. The wire id is one below the table id.
const knotSounds = ['entity.leash_knot.place', 'entity.leash_knot.break'].map((name) => `"soundId":${k.data.soundsByName[name].id - 1}}`)
const knotHeard = () => heard().split('+').filter((s) => knotSounds.some((id) => s.includes(id))).join('+') || 'none'
const spawned = async (type) => {
  await k.until(() => first(type), 2500)
  await k.sleep(300)
  return first(type)
}
// What holds the mob: "player", "knot", "nothing".
const holder = (e) => {
  const id = links.get(e.eid)
  if (id === actor.eid) return 'player'
  const other = watcher.entities.get(id)
  return other && other.alive ? other.type : 'nothing'
}
const pig = async (x = 4.5, z = 4.5, type = 'pig') => {
  await command(`/summon ${type} ${x} ${Y} ${z} {NoAI:0b}`)
  return spawned(type)
}
const near = (e, x, z, reach) => Math.hypot(e.x - x, e.z - z) < reach

async function start (type = 'pig') {
  await clear()
  await command(`/tp Boater 2.5 ${Y} 4.5`, 400)
  links.clear()
  return pig(4.5, 4.5, type)
}

// How many leads `act` makes fall.
const dropping = async (act) => {
  const before = leadsSeen()
  await act()
  return leadsSeen() - before
}

async function lead (e) {
  await give('lead', 3)
  k.interact(actor, e.eid, false)
  await k.sleep(700)
}

async function tying () {
  const e = await start()
  await lead(e)
  say('tie', { holder: holder(e) })
  await give(null)
  const dropped = await dropping(async () => { k.interact(actor, e.eid, false); await k.sleep(800) })
  say('untie', { holder: holder(e), dropped })
  await command('/kill @e[type=item]', 300)
}

async function refused () {
  for (const type of ['zombie', 'squid']) {
    await command(type === 'zombie' ? '/difficulty easy' : '/gamerule doMobSpawning false')
    const e = await start(type)
    await lead(e)
    say('refuse_' + type, { holder: holder(e) })
  }
}

// The pig is dragged and walks after its holder; too far away the lead tears.
async function pulling () {
  const e = await start()
  await lead(e)
  await command(`/tp Boater -4.5 ${Y} 4.5`, 100)
  await k.until(() => near(e, -4.5, 4.5, 6), 8000)
  say('follow', { holder: holder(e), near: near(e, -4.5, 4.5, 6) })
  const dropped = await dropping(async () => {
    await command(`/tp Boater -5.5 ${Y + 30} 4.5`, 100)
    await command('/gamemode creative Boater')
    await k.sleep(1000)
  })
  say('snap', { holder: holder(e), dropped })
  await command('/gamemode survival Boater')
}

async function knots () {
  const e = await start()
  await set(2, Y, 6, 'oak_fence')
  await lead(e)
  heard()
  await command(`/tp Boater 2.5 ${Y} 4.5`, 300)
  await give(null)
  click(2, Y, 6, NORTH)
  const knot = await spawned('leash_knot')
  await k.sleep(400)
  say('knot', { at: knot ? `${knot.x},${knot.y},${knot.z}` : 'none', holder: holder(e), sound: knotHeard() })
  // Standing back, so that a lead that drops is not picked up at once.
  await command(`/tp Boater 2.5 ${Y} 2.2`, 300)
  const clicked = await dropping(async () => { k.interact(actor, knot.eid, false); await k.sleep(1000) })
  say('knot_click', { knot: knot.alive, holder: holder(e), dropped: clicked })
  await command('/kill @e[type=item]', 300)
  await command(`/tp Boater 2.5 ${Y} 4.5`, 300)
  await lead(e)
  await give(null)
  click(2, Y, 6, NORTH)
  const again = await spawned('leash_knot')
  await k.sleep(400)
  await command(`/tp Boater 2.5 ${Y} 2.2`, 300)
  const hit = await dropping(async () => { k.attack(actor, again.eid); await k.sleep(1200) })
  say('knot_hit', { knot: again.alive, holder: holder(e), dropped: hit })
}

async function fenceGone () {
  const e = await start()
  await set(2, Y, 6, 'oak_fence')
  await lead(e)
  await give(null)
  click(2, Y, 6, NORTH)
  const knot = await spawned('leash_knot')
  await command(`/tp Boater 2.5 ${Y} 2.2`, 300)
  const dropped = await dropping(async () => {
    await set(2, Y, 6, 'air')
    await k.until(() => !knot.alive, 12000)
    await k.sleep(1000)
  })
  say('fence_gone', { knot: knot.alive, holder: holder(e), dropped })
}

async function death () {
  const e = await start()
  await lead(e)
  const dropped = await dropping(() => command('/kill @e[type=pig]', 1500))
  say('death', { gone: !e.alive, dropped })
}

async function main () {
  await w.ready()
  await tying()
  await refused()
  await pulling()
  await knots()
  await fenceGone()
  await death()
  w.close()
}

main().catch((err) => { console.log('crash ' + err.stack); process.exit(1) })
