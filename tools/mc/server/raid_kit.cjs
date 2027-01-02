'use strict'
// Shared half of the raid scenarios: what the bot hears of a raid, its raiders and a one-villager village.
const EFFECT_BAD_OMEN = 31
const EFFECT_HERO = 32
const HEAD_SLOT = 5
const MAINHAND_SLOT = 0
const RAIDERS = ['pillager', 'vindicator', 'evoker', 'witch', 'ravager', 'vex']

// The enchantment names on an item, without their namespace.
const enchantments = (item) => (item.nbtData?.value?.Enchantments?.value?.value || []).map((x) => x.id.value.replace('minecraft:', ''))

// Boss bar titles, own effects and who wears what on the head.
function listen(bot) {
  const got = { titles: [], effects: [], heads: new Map(), hands: new Map() }
  bot.client.on('boss_bar', (d) => { if (d.title) got.titles.push(String(typeof d.title === 'string' ? d.title : JSON.stringify(d.title))) })
  bot.client.on('entity_effect', (d) => { if (d.entityId === bot.state.me) got.effects.push(d.effectId) })
  bot.client.on('entity_equipment', (d) => {
    for (const e of d.equipments) {
      const slot = e.slot & 0x7f
      if (slot === HEAD_SLOT && e.item.present) got.heads.set(d.entityId, bot.data.items[e.item.itemId].name)
      if (slot === MAINHAND_SLOT && e.item.present) got.hands.set(d.entityId, enchantments(e.item))
    }
  })
  return got
}

const living = (bot, species) => bot.of(species).filter((e) => !bot.dead(e))
const raiders = (bot) => RAIDERS.flatMap((s) => living(bot, s))

// A villager walled in with a bed and a composter makes a village.
async function village(bot, g = bot.state.ground, x = 0) {
  await bot.cmd(`fill ${x - 9} ${g} -3 ${x - 3} ${g + 3} 3 minecraft:stone hollow`, 300)
  await bot.cmd(`setblock ${x - 7} ${g} -1 minecraft:red_bed[part=foot,facing=east]`)
  await bot.cmd(`setblock ${x - 6} ${g} -1 minecraft:red_bed[part=head,facing=east]`)
  await bot.cmd(`setblock ${x - 5} ${g} 1 minecraft:composter`)
  await bot.cmd('time set day')
  await bot.cmd(`summon minecraft:villager ${x - 6.5} ${g} 0.5`, 300)
  await bot.ticks(200)
}

module.exports = { EFFECT_BAD_OMEN, EFFECT_HERO, RAIDERS, listen, living, raiders, village }
