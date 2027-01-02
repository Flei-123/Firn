'use strict'
// Effects across a restart: `write` leaves a mob and the player under effects, a lingering cloud and a stuck tipped arrow,
// `read` looks at what came back. `node bot_effects_persist.cjs host port write|read`, run by mob_persist_run.sh.
const { run } = require('./mob_kit.cjs')

const phase = process.argv[4]
const Y = 150
const KEY_COLOR = 10
const SPEED = 1
const PEN = 8
const CLOUD_AT = 18

const meta = new Map()
const speeds = []

function listen(bot) {
  bot.client.on('entity_metadata', (d) => {
    const own = meta.get(d.entityId) || meta.set(d.entityId, {}).get(d.entityId)
    for (const m of d.metadata) own[m.key] = m.value
  })
  bot.client.on('entity_effect', (d) => { if (d.effectId === SPEED) speeds.push(d.amplifier) })
}

// Leaving and coming back brings an entity under a new record; the old one stays listed as gone.
const present = (bot, species) => bot.of(species).filter((e) => !e.gone && e.y >= Y - 1)
const color = (e) => (e && (meta.get(e.id) || {})[KEY_COLOR]) || 0

function equip(bot, slot, name, potion) {
  const item = { present: true, itemId: bot.data.itemsByName[name].id, itemCount: 1 }
  if (potion) item.nbtData = { type: 'compound', name: '', value: { Potion: { type: 'string', value: `minecraft:${potion}` } } }
  bot.client.write('set_creative_slot', { slot, item })
}

async function standAt(bot, x, z) {
  await bot.cmd(`tp MobBot ${x.toFixed(1)} ${Y}.0 ${z.toFixed(1)}`, 500)
  await bot.stand(x, Y, z)
}

async function shootArrow(bot) {
  await standAt(bot, 0.5, 5.5)
  // Creative slot packets only count while in creative.
  equip(bot, 36, 'bow')
  equip(bot, 37, 'tipped_arrow', 'poison')
  bot.client.write('held_item_slot', { slotId: 0 })
  await bot.ticks(10)
  await bot.cmd('gamemode survival MobBot', 300)
  bot.client.write('look', { yaw: -90, pitch: 25, onGround: true })
  bot.client.write('use_item', { hand: 0 })
  await bot.ticks(30)
  bot.client.write('block_dig', { status: 5, location: { x: 0, y: 0, z: 0 }, face: 0, sequence: 0 })
  await bot.ticks(20)
  await bot.cmd('gamemode creative MobBot', 300)
  // The bow and what the arrow left over would fill the slots the read looks at.
  await bot.cmd('clear MobBot', 300)
}

async function write(bot) {
  for (const rule of ['doMobSpawning false', 'doDaylightCycle false', 'doMobLoot false']) await bot.cmd(`gamerule ${rule}`)
  await bot.cmd('time set midnight')
  await bot.cmd(`fill -2 ${Y - 1} -3 22 ${Y - 1} 7 minecraft:stone`, 500)
  await bot.cmd('kill @e[type=!player]', 500)
  for (const [dx, dz] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) await bot.cmd(`setblock ${PEN + dx} ${Y} ${dz} minecraft:stone`, 100)
  const cow = await bot.summon('cow', PEN + 0.5, Y, 0.5)
  await bot.cmd('effect give @e[type=minecraft:cow] minecraft:invisibility 600')
  await bot.cmd('effect give @e[type=minecraft:cow] minecraft:slowness 600 2')
  await shootArrow(bot)
  await bot.cmd('effect give MobBot minecraft:speed 600 0')
  await bot.cmd('effect give MobBot minecraft:speed 40 1')
  await standAt(bot, CLOUD_AT + 0.5, 0.5)
  equip(bot, 36, 'lingering_potion', 'slowness')
  bot.client.write('held_item_slot', { slotId: 0 })
  await bot.ticks(5)
  bot.client.write('look', { yaw: 0, pitch: 90, onGround: true })
  bot.client.write('use_item', { hand: 0 })
  await bot.ticks(15)
  await standAt(bot, 2.5, -2.5)
  await bot.ticks(5)
  return { cow: color(cow), arrows: bot.of('arrow').length }
}

async function read(bot) {
  const got = {}
  // Entities that were already there at the join were sent before this script listened: leave and come back.
  await standAt(bot, 500.5, 500.5)
  await bot.ticks(20)
  await standAt(bot, 2.5, -2.5)
  // The cloud first: it only lives half a minute.
  got.cloud = (await bot.until(() => present(bot, 'area_effect_cloud').length, 100)) || 0
  const cow = await bot.until(() => present(bot, 'cow')[0], 200)
  await bot.ticks(40)
  got.cowBack = !!cow
  got.cow = color(cow)
  const arrow = present(bot, 'arrow')[0]
  got.arrowColor = color(arrow)
  if (arrow) {
    await bot.cmd('gamemode survival MobBot', 300)
    await standAt(bot, arrow.x, arrow.z)
    await bot.ticks(20)
    got.pickedUp = bot.state.picked || ''
  }
  await bot.ticks(900)
  got.speed = speeds.filter((a, i) => a !== speeds[i - 1]).join()
  return got
}

run(async (bot, facts) => {
  listen(bot)
  const note = (item) => {
    if (item && item.present && item.itemId === bot.data.itemsByName.tipped_arrow.id) {
      bot.state.picked = item.nbtData ? item.nbtData.value.Potion.value : 'plain'
    }
  }
  bot.client.on('set_slot', (d) => note(d.item))
  bot.client.on('window_items', (d) => d.items.forEach(note))
  await standAt(bot, 2.5, -2.5)
  facts[phase] = phase === 'write' ? await write(bot) : await read(bot)
}, 240000)
