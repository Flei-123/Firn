'use strict'
// Village bell and doors against vanilla: who rings it and what follows, villagers and raiding vindicators at wooden doors.
// `node bot_mobdoors.cjs host port [scenario]`.
const { run } = require('./mob_kit.cjs')
const { reset } = require('./mob_watch.cjs')
const { RAIDERS, living, village } = require('./raid_kit.cjs')
const { BELL, listen, click, ringsAfter } = require('./bell_kit.cjs')

const FACE = { top: 1, north: 2, west: 4 }

// A snowball from two blocks west of the bell, aimed a little down at its body.
async function throwAtBell(bot) {
  await bot.hold('snowball')
  await bot.goto(-0.5, 0.5)
  bot.client.write('look', { yaw: -90, pitch: 22, onGround: true })
  await bot.ticks(3)
  bot.client.write('use_item', { hand: 0, sequence: 0 })
}

async function bell(bot, got) {
  const g = bot.state.ground
  await bot.cmd(`setblock 2 ${g} 0 minecraft:bell[attachment=floor,facing=east]`, 300)
  const facts = {}
  facts.byHand = await ringsAfter(bot, got, () => click(bot, BELL(g), FACE.west, 0.5))
  facts.byHandSide = await ringsAfter(bot, got, () => click(bot, BELL(g), FACE.north, 0.5))
  facts.byHandTop = await ringsAfter(bot, got, () => click(bot, BELL(g), FACE.top, 1))
  facts.byHandHigh = await ringsAfter(bot, got, () => click(bot, BELL(g), FACE.west, 0.9))
  facts.byRedstone = await ringsAfter(bot, got, () => bot.cmd(`setblock 2 ${g} 1 minecraft:redstone_block`))
  facts.onRelease = await ringsAfter(bot, got, () => bot.cmd(`setblock 2 ${g} 1 minecraft:air`))
  facts.byProjectile = await ringsAfter(bot, got, () => throwAtBell(bot))
  return facts
}

const glows = (got, e) => !!e && got.glowing.has(e.id)

async function raiderAt(bot, species, x, z) {
  const known = new Set(bot.of(species).map((e) => e.id))
  await bot.cmd(`summon minecraft:${species} ${x} ${bot.state.ground} ${z} {NoAI:1b,PersistenceRequired:1b}`, 300)
  return bot.until(() => bot.of(species).find((e) => !known.has(e.id)), 40)
}

async function glow(bot, got) {
  const g = bot.state.ground
  await bot.cmd(`setblock 2 ${g} 0 minecraft:bell[attachment=floor,facing=east]`, 300)
  const near = await raiderAt(bot, 'pillager', 14.5, 0.5)
  const far = await raiderAt(bot, 'witch', 2.5, 40.5)
  const beyond = await raiderAt(bot, 'pillager', 2.5, -56.5)
  const vex = await raiderAt(bot, 'vex', 8.5, 0.5)
  const before = got.resonations
  await click(bot, BELL(g), FACE.west, 0.5)
  await bot.ticks(20)
  const early = glows(got, near)
  await bot.ticks(50)
  const facts = { early, near: glows(got, near), far: glows(got, far), beyond: glows(got, beyond), vex: glows(got, vex) }
  facts.resonates = got.resonations > before
  await bot.cmd('kill @e[type=!player]', 600)
  return facts
}

const close = (e, x, z, reach) => Math.hypot(e.x - x, e.z - z) < reach

async function settledVillager(bot, x, z, bed) {
  const g = bot.state.ground
  await bot.cmd(`setblock ${bed[0]} ${g} ${bed[1]} minecraft:red_bed[part=foot,facing=west]`)
  await bot.cmd(`setblock ${bed[0] - 1} ${g} ${bed[1]} minecraft:red_bed[part=head,facing=west]`)
  await bot.cmd('time set day')
  const known = new Set(bot.of('villager').map((e) => e.id))
  await bot.cmd(`summon minecraft:villager ${x} ${g} ${z}`, 300)
  const villager = await bot.until(() => bot.of('villager').find((e) => !known.has(e.id)), 40)
  await bot.ticks(240)
  return villager
}

async function hide(bot) {
  const g = bot.state.ground
  await bot.cmd(`setblock 2 ${g} 0 minecraft:bell[attachment=floor,facing=east]`, 300)
  const villager = await settledVillager(bot, 6.5, 6.5, [-7, -8])
  await bot.cmd(`tp @e[type=minecraft:villager] 6.5 ${g} 6.5`, 300)
  await click(bot, BELL(g), FACE.west, 0.5)
  const home = await bot.until(() => close(villager, -7.5, -7.5, 3.5), 280)
  return { runsHome: !!home }
}

async function meet(bot) {
  const g = bot.state.ground
  await bot.cmd(`setblock 6 ${g} 6 minecraft:bell[attachment=floor,facing=east]`, 300)
  const villager = await settledVillager(bot, -6.5, -6.5, [-7, -8])
  await bot.cmd('time set 9100')
  const came = await bot.until(() => close(villager, 6.5, 6.5, 4), 500)
  return { gathersAtBell: !!came }
}

// A stone hut with its door in the east wall and a bed inside; the villager starts outside at bedtime.
async function hut(bot, got, door) {
  const g = bot.state.ground
  await bot.cmd(`fill 1 ${g - 1} -2 6 ${g + 2} 2 minecraft:stone hollow`, 300)
  await bot.cmd(`setblock 6 ${g} 0 minecraft:${door}[half=lower,facing=west]`)
  await bot.cmd(`setblock 6 ${g + 1} 0 minecraft:${door}[half=upper,facing=west]`)
  got.watchDoor(door, 6, g, 0)
  await bot.cmd(`setblock 4 ${g} 0 minecraft:red_bed[part=foot,facing=west]`)
  await bot.cmd(`setblock 3 ${g} 0 minecraft:red_bed[part=head,facing=west]`)
  await bot.cmd('time set 12500')
  await bot.goto(11, 8)
  await bot.cmd(`summon minecraft:villager 9.5 ${g} 0.5`, 300)
  const villager = await bot.until(() => bot.of('villager').find((e) => !bot.dead(e)), 40)
  const inside = await bot.until(() => villager.x < 5.5 && close(villager, 3.5, 0.5, 2), 600)
  await bot.ticks(100)
  return { opens: got.door.opened, inside: !!inside, shutBehind: got.door.opened && !got.door.open }
}

const woodDoor = (bot, got) => hut(bot, got, 'oak_door')
const ironDoor = (bot, got) => hut(bot, got, 'iron_door')

// A walled passage: vindicator west of the door, a villager east of it. Beside the door a hatch at head height lets them see
// each other; a body does not fit through.
async function passage(bot, got) {
  const g = bot.state.ground
  await bot.cmd(`fill 2 ${g} -2 10 ${g + 2} 2 minecraft:stone`, 300)
  await bot.cmd(`fill 3 ${g} 0 9 ${g + 1} 1 minecraft:air`)
  await bot.cmd(`setblock 6 ${g} 1 minecraft:stone`)
  await bot.cmd(`setblock 6 ${g} 0 minecraft:oak_door[half=lower,facing=east]`)
  await bot.cmd(`setblock 6 ${g + 1} 0 minecraft:oak_door[half=upper,facing=east]`)
  got.watchDoor('oak_door', 6, g, 0)
  await bot.cmd(`summon minecraft:villager 8.5 ${g} 1.5 {NoAI:1b,PersistenceRequired:1b}`, 300)
  await bot.cmd('effect give @e[type=minecraft:villager,x=8,y=' + g + ',z=0,distance=..3] minecraft:resistance 1000 4', 300)
}

async function calmVindicator(bot, got) {
  const g = bot.state.ground
  await passage(bot, got)
  await bot.cmd(`summon minecraft:vindicator 4.5 ${g} 1.5 {PersistenceRequired:1b}`, 300)
  await bot.ticks(300)
  return { opens: got.door.opened, cracks: got.door.cracked }
}

async function raidingVindicator(bot, got) {
  const g = bot.state.ground
  await village(bot)
  await bot.cmd('effect give MobBot minecraft:bad_omen 1000 0', 400)
  await bot.until(() => living(bot, 'pillager').length >= 3, 900)
  for (const species of RAIDERS) await bot.cmd(`kill @e[type=minecraft:${species}]`, 200)
  const vindicator = await bot.until(() => living(bot, 'vindicator')[0], 900)
  if (!vindicator) return { came: false }
  await passage(bot, got)
  await bot.cmd(`tp @e[type=minecraft:vindicator,limit=1] 4.5 ${g} 1.5`, 300)
  const through = await bot.until(() => living(bot, 'vindicator').some((e) => e.x > 6.7 && close(e, 8.5, 1.5, 3)), 600)
  const facts = { came: true, opens: got.door.opened || got.door.gone, getsThrough: !!through }
  for (const species of RAIDERS) await bot.cmd(`kill @e[type=minecraft:${species}]`, 200)
  return facts
}

const SCENARIOS = { bell, glow, hide, meet, woodDoor, ironDoor, calmVindicator, raidingVindicator }

run(async (bot, facts) => {
  const only = process.argv[4] && process.argv[4].split(',')
  const got = listen(bot)
  await bot.cmd('difficulty hard')
  await bot.cmd('gamerule doMobSpawning false')
  await bot.cmd('gamerule doDaylightCycle false')
  await bot.cmd('gamerule doWeatherCycle false')
  await bot.cmd('gamerule doPatrolSpawning false')
  await bot.cmd('gamerule doTraderSpawning false')
  for (const [name, scenario] of Object.entries(SCENARIOS)) {
    if (only && !only.includes(name)) continue
    await reset(bot)
    await bot.cmd('effect clear MobBot')
    await bot.cmd(`fill -12 ${bot.state.ground - 1} -12 12 ${bot.state.ground - 1} 12 minecraft:grass_block`, 300)
    facts[name] = await scenario(bot, got)
  }
  await reset(bot)
}, 900000)
