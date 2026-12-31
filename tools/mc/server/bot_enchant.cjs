// SPDX-License-Identifier: MPL-2.0
// bot_enchant.cjs <host> <port>: health left after hits that only one protection enchantment reduces.
'use strict'
const { api } = require('./box_api.cjs')
const { startBot } = require('./box_wire763.cjs')

// Helmet, chestplate, leggings, boots in the player inventory window.
const ARMOR = ['iron_helmet', 'iron_chestplate', 'iron_leggings', 'iron_boots']
const FIRST_ARMOR_SLOT = 5
const HIT = 10
// Each damage type bypasses armor points or not, which shows where protection is applied.
const CASES = {
  plain_magic: ['magic', null],
  protection_magic: ['magic', ['protection', 4]],
  protection_generic_attack: ['cactus', ['protection', 2]],
  feather_fall: ['fall', ['feather_falling', 4]],
  fire_on_fire: ['on_fire', ['fire_protection', 3]],
  blast_explosion: ['explosion', ['blast_protection', 4]],
  projectile_arrow: ['arrow', ['projectile_protection', 4]],
  fire_against_magic: ['magic', ['fire_protection', 4]],
}

async function main() {
  let health = 20
  const bot = await startBot('KeepBot', (c) => c.on('update_health', (p) => { health = Math.round(p.health * 100) / 100 }))
  const a = api(bot)
  await a.command('gamerule naturalRegeneration false')
  await a.command('difficulty normal')
  const out = {}
  for (const [name, [type, enchantment]] of Object.entries(CASES)) {
    await a.command('gamemode creative')
    for (let k = 0; k < ARMOR.length; k++) await a.give(FIRST_ARMOR_SLOT + k, ARMOR[k], 1, enchantment ? { enchantments: [enchantment] } : undefined)
    await a.command('gamemode survival')
    await a.command('effect give @s instant_health 1 5')
    await a.ticks(30)
    const before = health
    await a.command(`damage @s ${HIT} minecraft:${type}`)
    await a.ticks(10)
    out[name] = [before, health]
  }
  out.errors = bot.w.errors
  console.log(JSON.stringify(out))
  process.exit(0)
}

main().catch((e) => { console.error(e); process.exit(1) })
