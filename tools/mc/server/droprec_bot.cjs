'use strict'
// Dropped items and experience orbs across a restart: `write` drops an enchanted sword, a pile of apples and a stick and summons
// two orbs; `read` prints what lies there, then picks up all but the last item and orb. usage: droprec_bot.cjs <host> <port> write|read
const kit = require('./record_kit.cjs')

const { k, tagFor, describe } = kit
const [host, port, phase] = process.argv.slice(2)
const Y = 150
// Drop places far enough apart that nothing merges and a player collects one thing at a time.
const ITEMS = [{ x: 2.5, item: 'diamond_sword', count: 1, tag: tagFor('Edge', 'sharpness', 3) },
  { x: 8.5, item: 'apple', count: 12, tag: tagFor('Snack', 'unbreaking', 1) },
  { x: 40.5, item: 'stick', count: 5, tag: tagFor('Stays', 'unbreaking', 2) }]
const ORBS = [{ x: 20.5, value: 37 }, { x: 52.5, value: 3 }]
// Further from every orb than the 8 blocks in which one follows a player.
const AWAY_Z = -20.5
// Long enough that an age reset to zero by the restart is unmistakable.
const AGE_TICKS = 900

const { bot, serverTicks, command, hold, beside, settle, leave } = kit.connect(host, port, 'Dropper', Y)
const orbs = new Map()
let experience = 0
bot.c.on('spawn_entity_experience_orb', (d) => orbs.set(d.entityId, d))
bot.c.on('entity_destroy', (d) => { for (const id of d.entityIds) orbs.delete(id) })
bot.c.on('experience', (d) => { experience = d.totalExperience })

// Drops the whole held stack, as Ctrl+Q does.
const dropStack = () => bot.c.write('block_dig', { status: 3, location: { x: 0, y: 0, z: 0 }, face: 0, sequence: 0 })
// Only the platform: caves below may hold loot of mobs that died before the rules applied.
const lying = () => k.of(bot, 'item').filter((e) => e.meta[8] && e.y > Y - 2)

async function write () {
  await command(`/fill -2 ${Y - 1} -22 30 ${Y - 1} 8 minecraft:stone`, 800)
  await command(`/fill 31 ${Y - 1} -22 56 ${Y - 1} 8 minecraft:stone`, 800)
  // No loot of passing or killed mobs among what the gate counts.
  await command('/gamerule doMobSpawning false')
  await command('/gamerule doMobLoot false')
  await command('/kill @e[type=!player]', 800)
  await command('/kill @e[type=item]', 800)
  for (const drop of ITEMS) {
    await beside(drop.x, 0.5)
    await hold(drop.item, drop.tag, drop.count)
    k.look(bot, 0, 90)
    await k.sleep(200)
    dropStack()
    await k.until(() => lying().some((e) => Math.abs(e.x - drop.x) < 2), 20000)
    // Away before the pickup delay of 40 ticks is over.
    await beside(drop.x, AWAY_Z)
  }
  for (const orb of ORBS) await command(`/summon experience_orb ${orb.x} ${Y + 0.5} 0.5 {Value:${orb.value}}`, 600)
  await serverTicks(AGE_TICKS)
}

const itemLine = (e) => `item ${describe(e.meta[8])} y=${Math.round(e.y)}`

async function read () {
  await beside(8.5, AWAY_Z)
  await k.until(() => lying().length >= ITEMS.length && orbs.size >= ORBS.length, 30000)
  await serverTicks(40)
  for (const line of lying().map(itemLine).sort()) console.log(line)
  for (const line of [...orbs.values()].map((o) => `orb ${o.count} y=${Math.round(o.y)}`).sort()) console.log(line)
  await command('/gamemode survival Dropper')
  for (const drop of ITEMS.slice(0, -1)) {
    const e = lying().find((i) => Math.abs(i.x - drop.x) < 3)
    if (!e) continue
    await beside(e.x, e.z)
    await k.until(() => !e.alive, 20000)
  }
  const orb = [...orbs.values()].find((o) => o.count === ORBS[0].value)
  if (orb) await beside(orb.x, orb.z)
  await k.until(() => experience >= ORBS[0].value, 20000)
  await serverTicks(20)
  for (const line of bot.inventory.filter((i) => i && i.present).map((i) => 'picked ' + describe(i)).sort()) console.log(line)
  console.log('xp ' + experience)
  await beside(8.5, AWAY_Z)
}

kit.run(async () => {
  await settle(0.5)
  if (phase === 'write') await write()
  else {
    await command('/clear Dropper', 500)
    await read()
  }
  leave()
})
