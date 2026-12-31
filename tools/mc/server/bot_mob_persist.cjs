'use strict'
// One life of a server: `write` puts mobs into pens on a platform high above a generated world and prints what stands there,
// `read` (after the restart) prints what is there again. `node bot_mob_persist.cjs host port write|read`
const { run } = require('./mob_kit.cjs')

const phase = process.argv[4]
const Y = 150
const PENS = { pig: 0, sheep: 4, cow: 8, chicken: 12, zombie: 16 }
const DOOMED_AT = 20

async function pen(bot, x) {
  for (const [dx, dz] of [[1, 0], [-1, 0], [0, 1], [0, -1], [1, 1], [-1, -1], [1, -1], [-1, 1]]) {
    for (let dy = 0; dy < 2; dy++) await bot.cmd(`setblock ${x + dx} ${Y + dy} ${dz} minecraft:stone`, 60)
  }
}

// Teleported there: vanilla rejects a jump of many blocks as moving too quickly.
async function beside(bot, mob) {
  await bot.cmd(`tp MobBot ${(mob.x - 1.5).toFixed(1)} ${Y + 2}.0 ${mob.z.toFixed(1)}`, 500)
  await bot.stand(mob.x - 1.5, Y + 2, mob.z, -90)
}

// One zombie in twenty comes as a baby; the check wants the same set on both servers.
async function summonGrown(bot, species, x) {
  for (;;) {
    const mob = await bot.summon(species, x + 0.5, Y, 0.5)
    await bot.ticks(5)
    if (!mob.baby) return mob
    await bot.cmd(`kill @e[type=${species}]`, 1500)
  }
}

async function build(bot) {
  await bot.cmd('gamerule doMobSpawning false')
  await bot.cmd('gamerule doDaylightCycle false')
  await bot.cmd('time set midnight')
  await bot.cmd(`fill -2 ${Y - 1} -3 22 ${Y - 1} 3 minecraft:stone`, 500)
  await bot.cmd('kill @e[type=!player]', 500)
  const mobs = {}
  for (const [species, x] of Object.entries(PENS)) {
    await pen(bot, x)
    mobs[species] = await summonGrown(bot, species, x)
  }
  await pen(bot, DOOMED_AT)
  const doomed = await bot.summon('pig', DOOMED_AT + 0.5, Y, 0.5)
  await bot.ticks(20)
  await bot.hold('stick')
  await bot.ticks(20)
  await beside(bot, mobs.pig)
  bot.attack(mobs.pig)
  await bot.hold('shears')
  await beside(bot, mobs.sheep)
  bot.interact(mobs.sheep)
  await bot.hold('cow_spawn_egg')
  await beside(bot, mobs.cow)
  bot.interact(mobs.cow)
  await bot.hold('netherite_sword')
  for (let i = 0; i < 4 && !bot.dead(doomed); i++) {
    await beside(bot, doomed)
    bot.attack(doomed)
    await bot.ticks(13)
  }
  await bot.ticks(40)
}

// What can be seen of every mob, in an order both lives agree on. Items the shearing and the kill left are not mobs.
function snapshot(bot) {
  const names = [...Object.keys(PENS)].map((n) => [bot.data.entitiesByName[n].id, n])
  const known = new Map(names)
  // Only the platform: the generated world below has animals of its own.
  return [...bot.entities.values()].filter((e) => !e.gone && known.has(e.type) && e.y >= Y - 1).map((e) => ({
    species: known.get(e.type),
    x: e.x,
    y: e.y,
    z: e.z,
    health: e.health,
    baby: !!e.baby,
    wool: e.wool || 0,
  })).sort((a, b) => a.species.localeCompare(b.species) || a.baby - b.baby)
}

run(async (bot, facts) => {
  await bot.cmd(`tp MobBot 8.0 ${Y + 3} -2.0`, 500)
  await bot.stand(8, Y + 3, -2)
  if (phase === 'write') await build(bot)
  else await bot.ticks(100)
  facts.mobs = snapshot(bot)
}, 240000)
