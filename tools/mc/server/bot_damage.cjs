'use strict'
// Damage: amounts and the invulnerability window, armor, falling, the deadly hit and the respawn.
const { run, NAME } = require('./vitals_bot.cjs')

const ARMOR_SLOTS = [['iron_helmet', 5], ['iron_chestplate', 6], ['iron_leggings', 7], ['iron_boots', 8]]

async function setup(b) {
  await b.cmd('gamerule naturalRegeneration false')
  await b.cmd('gamemode survival')
}

async function invulnerability(b) {
  await b.mark('single')
  await b.cmd(`damage ${NAME} 3`, 1500)
  await b.mark('window')
  await b.cmd(`damage ${NAME} 3`, 100)
  await b.cmd(`damage ${NAME} 5`, 100)
  await b.cmd(`damage ${NAME} 4`, 1500)
}

async function armored(b) {
  await b.cmd('gamemode creative')
  for (const [item, slot] of ARMOR_SLOTS) await b.give(slot, item)
  await b.cmd('gamemode survival', 800)
  await b.mark('armor')
  await b.cmd(`damage ${NAME} 8 minecraft:mob_attack`, 1500)
  await b.mark('bypass')
  await b.cmd(`damage ${NAME} 4 minecraft:magic`, 1500)
  await b.cmd('gamemode creative')
  for (const [, slot] of ARMOR_SLOTS) await b.give(slot, 'air', 0)
  await b.cmd('gamemode survival')
}

// Lifts the bot above where it stands and lets it drop back down onto `ground`.
async function fallOnto(b, ground, height) {
  await b.cmd(`setblock ~ ~-1 ~ ${ground}`)
  await b.cmd(`tp ${NAME} ~ ~${height} ~`, 1200)
  await b.mark(`fall on ${ground}`)
  await b.travel(0, -height, 0, { steps: Math.ceil(height / 0.8) })
  await b.sleep(1000)
}

async function deadly(b) {
  await b.mark('death')
  await b.cmd(`damage ${NAME} 100 minecraft:cactus`, 1500)
  await b.mark('respawn')
  await b.respawn()
}

run(async (b) => {
  b.watch('settle', true)
  await setup(b)
  await invulnerability(b)
  await b.reset()
  await armored(b)
  await b.reset()
  await fallOnto(b, 'grass_block', 8)
  await b.reset()
  await fallOnto(b, 'hay_block', 13)
  await b.reset()
  await fallOnto(b, 'slime_block', 13)
  await b.reset()
  await deadly(b)
}, 200000)
