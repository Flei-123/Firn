'use strict'
// Death and experience: levels and points, what a death drops, picking it up again, the bed as spawn point and keepInventory.
const { run, NAME } = require('./vitals_bot.cjs')

const HOTBAR = 36
const HELMET = 5
// Far enough from the spawn that nothing is picked up by the respawned player.
const AWAY = 40

async function experience(b) {
  await b.mark('experience')
  for (const text of ['add %s 5 points', 'add %s 10', 'add %s 100 points', 'add %s 5 levels', 'set %s 3 points', 'set %s 30 levels', 'add %s -7 points',
    'add %s -2 levels']) await b.cmd('xp ' + text.replace('%s', NAME), 400)
  await b.cmd(`xp set ${NAME} 30 levels`, 400)
}

async function outfit(b) {
  await b.cmd('gamemode creative')
  await b.give(HOTBAR, 'stone', 5)
  await b.give(HOTBAR + 1, 'bread', 2)
  await b.give(HOTBAR + 2, 'iron_sword')
  await b.give(HELMET, 'iron_helmet')
  await b.cmd('gamemode survival', 800)
}

const walk = (b, blocks) => b.travel(blocks, 0, 0, { steps: Math.abs(blocks) * 3, onGround: true })

async function dieAway(b, name) {
  await outfit(b)
  await walk(b, AWAY)
  await b.sleep(1500)
  await b.mark(name)
  b.watch('watchDrops', true)
  await b.cmd(`damage ${NAME} 1000 minecraft:generic_kill`, 1500)
  await b.ticks(20)
  b.watch('watchDrops', false)
  await b.respawn()
  await b.cmd('gamemode survival')
  await b.sleep(3000)
}

async function collect(b) {
  // Orbs follow from 8 blocks, so the approach stops short of that.
  await walk(b, AWAY - 10)
  await b.mark('collect')
  await walk(b, 10)
  await b.sleep(5000)
  await walk(b, -AWAY)
  await b.sleep(1000)
}

// The bed lies two blocks east of where the bot stands; a click sets the spawn point, dying shows where it leads.
async function bed(b) {
  b.rebase()
  await b.cmd('setblock ~2 ~ ~ red_bed[part=foot,facing=east]', 100)
  await b.cmd('setblock ~3 ~ ~ red_bed[part=head,facing=east]', 300)
  await b.mark('use bed')
  await b.place(2, 0, 0, 1)
  await b.sleep(600)
  await b.mark('use again')
  await b.place(2, 0, 0, 1)
  await b.sleep(600)
  await walk(b, -12)
  await b.sleep(500)
  await b.mark('die with bed')
  await b.cmd(`damage ${NAME} 1000 minecraft:generic_kill`, 800)
  await b.respawn()
  await b.sleep(800)
  b.near('by the bed', 2, 0, 0, 3)
  await b.cmd('gamemode survival')
  await b.sleep(3000)
  await b.cmd('setblock ~-1 ~ ~ air', 50)
  await b.cmd(`setblock ${b.at(2, 0, 0)} air`, 50)
  await b.cmd(`setblock ${b.at(3, 0, 0)} air`, 200)
  await b.mark('die without bed')
  await b.cmd(`damage ${NAME} 1000 minecraft:generic_kill`, 800)
  await b.respawn()
  await b.sleep(800)
  await b.cmd('gamemode survival')
  await b.sleep(3000)
}

run(async (b) => {
  b.watch('settle', true)
  await b.cmd('gamerule spawnRadius 0')
  await b.cmd('gamerule keepInventory false')
  await b.cmd('gamerule doImmediateRespawn false')
  await b.reset()
  await experience(b)
  await dieAway(b, 'die with loot')
  await collect(b)
  await b.cmd('gamerule keepInventory true')
  await b.cmd(`xp set ${NAME} 30 levels`)
  await dieAway(b, 'die keeping')
  await b.cmd('gamerule keepInventory false')
  await b.cmd(`clear ${NAME}`)
  await bed(b)
}, 200000)
