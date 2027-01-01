'use strict'
// What the group scenarios watch on top of mob_kit.cjs (synced flags, entity events, held items) and their shared steps.
const HOTBAR_SLOT = 36

function watch(bot) {
  const got = { flags: new Map(), blocks: new Map(), status: new Map(), gear: new Map() }
  const set = (map, id) => map.get(id) || map.set(id, new Set()).get(id)
  bot.client.on('entity_metadata', (d) => {
    for (const m of d.metadata) {
      if (m.value === true) set(got.flags, d.entityId).add(m.key)
      else if (/block_state|^15$/.test(String(m.type)) && m.value) got.blocks.set(d.entityId, m.value)
    }
  })
  bot.client.on('entity_status', (d) => set(got.status, d.entityId).add(d.entityStatus))
  bot.client.on('entity_equipment', (d) => {
    for (const e of d.equipments) if (e.slot === 0 && e.item.present) got.gear.set(d.entityId, bot.data.items[e.item.itemId].name)
  })
  return got
}

async function reset(bot) {
  const g = bot.state.ground
  await bot.cmd('gamemode creative MobBot', 300)
  await bot.cmd('effect clear MobBot')
  // Twice: what dies first may split, convert or drop.
  await bot.cmd('kill @e[type=!player]', 1200)
  await bot.cmd('kill @e[type=!player]', 600)
  await bot.cmd(`fill -12 ${g} -12 12 ${g + 5} 12 minecraft:air`, 400)
  await bot.cmd('time set midnight')
  await bot.goto(0, 0)
}

// True once the survival bot is hurt within `limit` ticks; `each` runs while waiting.
async function hurtWithin(bot, limit, each) {
  await bot.cmd('effect give MobBot minecraft:instant_health 1 5', 100)
  const mark = bot.mark()
  for (let waited = 0; waited < limit; waited += 10) {
    if (bot.since(mark, 'own_health').some((ev) => ev.value < 20)) return true
    if (each) await each()
    await bot.ticks(10)
  }
  return false
}

async function summonAt(bot, species, x, z) {
  const e = await bot.summon(species, x, bot.state.ground, z)
  await bot.ticks(10)
  return e
}

// Puts `item` with a potion tag (or none) in the first hotbar slot.
async function holdPotion(bot, item, potion) {
  const nbtData = { type: 'compound', name: '', value: { Potion: { type: 'string', value: `minecraft:${potion}` } } }
  bot.client.write('set_creative_slot', { slot: HOTBAR_SLOT, item: { present: true, itemId: bot.data.itemsByName[item].id, itemCount: 1, nbtData } })
  bot.client.write('held_item_slot', { slotId: 0 })
  await bot.ticks(5)
}

module.exports = { watch, reset, hurtWithin, summonAt, holdPotion }
