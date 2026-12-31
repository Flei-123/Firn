'use strict'
// The spawner block: a spawn egg sets what it breeds, then batches, delays, spread, player range and light. Prints the
// measurements; check_mob_spawner.cjs judges them.
const { run } = require('./mob_kit.cjs')

const GROUND = -60
const SPOT = { x: 3, y: GROUND, z: 0 }
const SPAWN_EVENT = 2004
const TOP_FACE = 1

let sequence = 0

function eggOn(bot, at) {
  bot.client.write('block_place', { hand: 0, location: at, direction: TOP_FACE, cursorX: 0.5, cursorY: 1, cursorZ: 0.5, insideBlock: false, sequence: ++sequence })
}

// The id inside SpawnData of the last block entity packet for the spawner.
function bredType(seen) {
  const tag = seen.tags[seen.tags.length - 1]
  return tag?.value?.SpawnData?.value?.entity?.value?.id?.value ?? null
}

// Every `species` that appears within `ticks`, with tick and place of birth.
async function births(bot, species, ticks) {
  const known = new Set(bot.of(species).map((e) => e.id))
  const born = []
  const end = bot.now() + ticks
  while (bot.now() < end) {
    for (const e of bot.of(species)) {
      if (known.has(e.id)) continue
      known.add(e.id)
      born.push({ tick: e.born, x: e.x - (SPOT.x + 0.5), y: e.y - SPOT.y, z: e.z - (SPOT.z + 0.5) })
    }
    await bot.sleep(50)
  }
  return born
}

async function setUp(bot, species, seen) {
  await bot.cmd('kill @e[type=!player]', 600)
  await bot.cmd(`setblock ${SPOT.x} ${SPOT.y} ${SPOT.z} minecraft:air`)
  await bot.cmd(`setblock ${SPOT.x} ${SPOT.y} ${SPOT.z} minecraft:spawner`, 500)
  await bot.hold(`${species}_spawn_egg`)
  seen.tags.length = 0
  const at = bot.now()
  eggOn(bot, SPOT)
  return at
}

async function breeding(bot, seen, facts) {
  seen.events = 0
  const born = []
  const at = await setUp(bot, 'zombie', seen)
  // Cleared between batches, so that the cap of nearby mobs never stops one.
  for (let i = 0; i < 6; i++) {
    born.push(...await births(bot, 'zombie', 300))
    await bot.cmd('kill @e[type=zombie]', 0)
  }
  facts.type = bredType(seen)
  facts.born = born.map((b) => ({ ...b, tick: b.tick - at }))
  facts.effects = seen.events
}

async function away(bot, facts) {
  await bot.goto(60.5, 0.5)
  await bot.cmd('kill @e[type=!player]', 600)
  facts.far = (await births(bot, 'zombie', 900)).length
  await bot.goto(0.5, 0.5)
}

async function light(bot, seen, facts) {
  const lo = `${SPOT.x - 6} ${GROUND} ${SPOT.z - 6}`
  const hi = `${SPOT.x + 6} ${GROUND + 2} ${SPOT.z + 6}`
  await bot.cmd(`fill ${lo} ${hi} minecraft:light[level=15] replace minecraft:air`, 1500)
  await setUp(bot, 'zombie', seen)
  facts.lit = (await births(bot, 'zombie', 500)).length
  await setUp(bot, 'silverfish', seen)
  facts.litSilverfish = (await births(bot, 'silverfish', 500)).length
  // The floor under the spawner becomes host stone, which silverfish accept in any light.
  const floor = `${SPOT.x - 6} ${GROUND - 1} ${SPOT.z - 6} ${SPOT.x + 6} ${GROUND - 1} ${SPOT.z + 6}`
  await bot.cmd(`fill ${floor} minecraft:stone`, 1500)
  await setUp(bot, 'silverfish', seen)
  facts.stoneSilverfish = (await births(bot, 'silverfish', 900)).length
  await bot.cmd(`fill ${floor} minecraft:grass_block`, 1500)
  await bot.cmd(`fill ${lo} ${hi} minecraft:air replace minecraft:light`, 1500)
}

run(async (bot, facts) => {
  const seen = { tags: [], events: 0 }
  bot.client.on('tile_entity_data', (d) => seen.tags.push(d.nbtData))
  bot.client.on('world_event', (d) => { if (d.effectId === SPAWN_EVENT) seen.events++ })
  await bot.cmd('gamerule doMobSpawning false')
  await bot.cmd('gamerule doDaylightCycle false')
  await bot.cmd('time set midnight')
  await bot.goto(0.5, 0.5)
  await breeding(bot, seen, facts)
  await away(bot, facts)
  await light(bot, seen, facts)
}, 420000)
