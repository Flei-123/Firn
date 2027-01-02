// SPDX-License-Identifier: MPL-2.0
// What the crossbow and trident scenarios share: the own inventory with item tags, aiming, drawing and watching projectiles.
'use strict'

const Y = -60
const EAST = -90
const WEAPON = 36
const ARROWS = 37

const enchantments = (list) => ({
  type: 'compound', name: '', value: {
    Enchantments: {
      type: 'list', value: {
        type: 'compound',
        value: list.map(([id, lvl]) => ({ id: { type: 'string', value: `minecraft:${id}` }, lvl: { type: 'short', value: lvl } })),
      },
    },
  },
})

function watch(bot) {
  const slots = new Map()
  const shots = []
  let flags = 0
  const types = ['arrow', 'trident', 'lightning_bolt'].map((name) => [bot.data.entitiesByName[name].id, name])
  const names = new Map(types)
  bot.client.on('window_items', (d) => { if (d.windowId === 0) d.items.forEach((item, i) => slots.set(i, item)) })
  bot.client.on('set_slot', (d) => { if (d.windowId === 0 || d.windowId === -2) slots.set(d.slot, d.item) })
  bot.client.on('spawn_entity', (d) => {
    if (names.has(d.type)) shots.push({ name: names.get(d.type), id: d.entityId, x: d.x, z: d.z, vx: d.velocity?.x ?? d.velocityX, vz: d.velocity?.z ?? d.velocityZ, tick: bot.now() })
  })
  bot.client.on('entity_metadata', (d) => {
    if (d.entityId !== bot.state.me) return
    for (const m of d.metadata) if (m.key === 8 && (m.value & 4)) flags++
  })
  const tag = (slot, key) => slots.get(slot)?.nbtData?.value?.[key]?.value
  return {
    shots,
    // A creative client knows what it put there; the server does not echo it.
    put: (slot, item) => slots.set(slot, item),
    spins: () => flags,
    count: (slot) => (slots.get(slot)?.present ? slots.get(slot).itemCount : 0),
    wear: (slot) => tag(slot, 'Damage') || 0,
    enchant: (slot, name) => tag(slot, 'Enchantments')?.value?.find((e) => e.id.value === `minecraft:${name}`)?.lvl.value || 0,
    charged: () => tag(WEAPON, 'Charged') === 1,
    loaded: () => tag(WEAPON, 'ChargedProjectiles')?.value?.length || 0,
    fired: (mark, name) => shots.slice(mark).filter((s) => s.name === name),
  }
}

function actions(bot, seen) {
  const write = (name, data) => bot.client.write(name, data)
  return {
    async give(slot, name, count = 1, enchants = []) {
      const item = { present: true, itemId: bot.data.itemsByName[name].id, itemCount: count }
      if (enchants.length) item.nbtData = enchantments(enchants)
      write('set_creative_slot', { slot, item })
      seen.put(slot, item)
      write('held_item_slot', { slotId: 0 })
      await bot.sleep(250)
    },
    use: () => write('use_item', { hand: 0, sequence: 0 }),
    release: () => write('block_dig', { status: 5, location: { x: 0, y: 0, z: 0 }, face: 0, sequence: 0 }),
    async look(x, z, yaw, pitch) {
      await bot.cmd(`tp MobBot ${x} ${Y} ${z}`, 400)
      write('position_look', { x, y: Y, z, yaw, pitch, onGround: true })
      await bot.sleep(150)
    },
  }
}

module.exports = { Y, EAST, WEAPON, ARROWS, watch, actions }
