'use strict'
// Measures mob equipment on one server. `node bot_mobgear.cjs host port`.
const { run } = require('./mob_kit.cjs')

// Day 72 at midnight: full moon and an old world, so the local difficulty on hard is at its highest without chunk age.
const NIGHT = 72 * 24000 + 18000
const SLOT_MAINHAND = 0
const FEET = 2
const HEAD = 5
const ZOMBIES = Number(process.env.GEAR_ZOMBIES || 240)
const SKELETONS = Number(process.env.GEAR_SKELETONS || 60)
const BATCH = 40
const SPACING = 2

function watchGear(bot) {
  const gear = new Map()
  bot.client.on('entity_equipment', (d) => {
    const slots = gear.get(d.entityId) || {}
    for (const e of d.equipments) slots[e.slot] = e.item.present ? bot.data.items[e.item.itemId].name : null
    gear.set(d.entityId, slots)
  })
  return gear
}

async function clear(bot) {
  await bot.cmd('kill @e[type=!player]', 1500)
  await bot.cmd('kill @e[type=item]', 500)
}

async function census(bot, gear, species, total) {
  const got = { total: 0, armored: 0, boots: 0, sword: 0, shovel: 0, bow: 0 }
  for (let done = 0; done < total; done += BATCH) {
    const fresh = []
    for (let i = 0; i < BATCH; i++) {
      fresh.push(await bot.summon(species, 6.5 + (i % 8) * SPACING, bot.state.ground, -8.5 + Math.floor(i / 8) * SPACING))
    }
    await bot.ticks(10)
    for (const e of fresh) {
      const slots = gear.get(e.id) || {}
      got.total++
      if ([2, 3, 4, 5].some((s) => slots[s])) got.armored++
      if (slots[FEET]) got.boots++
      const held = slots[SLOT_MAINHAND] || ''
      for (const kind of ['sword', 'shovel', 'bow']) if (held.endsWith(kind)) got[kind]++
    }
    await clear(bot)
  }
  return got
}

// The sword is thrown first and the zombies appear where it came to rest, so that their wandering decides nothing.
async function pickUp(bot, gear) {
  const y = bot.state.ground
  await bot.goto(9, 1)
  const mark = bot.mark()
  await bot.hold('diamond_sword')
  // The drop key inside the inventory (click mode 4, whole stack) on the first hotbar slot.
  bot.client.write('window_click', { windowId: 0, stateId: 0, slot: 36, mouseButton: 1, mode: 4, changedSlots: [], cursorItem: { present: false } })
  await bot.goto(-12, 0)
  const thrown = await bot.until(() => bot.since(mark, 'item').find((ev) => ev.value.name === 'diamond_sword'), 100)
  const got = { thrown: !!thrown, picked: false, dropped: false }
  if (!thrown) return got
  await bot.ticks(60)
  const item = bot.entities.get(thrown.id)
  const zombies = []
  for (let i = 0; i < 16; i++) zombies.push(await bot.summon('zombie', item.x, y, item.z))
  got.picked = !!(await bot.until(() => zombies.find((z) => (gear.get(z.id) || {})[SLOT_MAINHAND] === 'diamond_sword'), 200))
  if (got.picked) {
    const killed = bot.mark()
    await bot.cmd('kill @e[type=zombie]', 500)
    got.dropped = !!(await bot.until(() => bot.since(killed, 'item').find((ev) => ev.value.name === 'diamond_sword'), 100))
  }
  await clear(bot)
  return got
}

run(async (bot, facts) => {
  const gear = watchGear(bot)
  await bot.cmd('gamerule doMobSpawning false')
  await bot.cmd('gamerule doDaylightCycle false')
  await bot.cmd('difficulty hard')
  await bot.cmd(`time set ${NIGHT}`)
  await bot.goto(0, 0)
  await clear(bot)
  facts.zombie = await census(bot, gear, 'zombie', ZOMBIES)
  facts.skeleton = await census(bot, gear, 'skeleton', SKELETONS)
  facts.pickup = await pickUp(bot, gear)
}, 600000)
