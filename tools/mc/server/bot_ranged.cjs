// SPDX-License-Identifier: MPL-2.0
// Crossbow, trident and the throwing drowned on a flat world. Prints the measurements; check_ranged.cjs judges them.
'use strict'
const { run } = require('./mob_kit.cjs')
const { watch, actions } = require('./ranged_kit.cjs')
const crossbow = require('./ranged/crossbow.cjs')
const trident = require('./ranged/trident.cjs')

const only = process.env.RANGED_ONLY ? process.env.RANGED_ONLY.split(',') : null
const cases = { ...crossbow, ...trident }

run(async (bot, facts) => {
  const seen = watch(bot)
  const t = { bot, seen, ...actions(bot, seen) }
  await bot.cmd('gamerule doMobSpawning false')
  await bot.cmd('time set noon')
  for (const [name, scenario] of Object.entries(cases)) {
    if (only && !only.includes(name)) continue
    await bot.cmd('gamemode creative', 300)
    await bot.cmd('clear MobBot', 300)
    await bot.cmd('kill @e[type=!player]', 500)
    facts[name] = await scenario(t)
  }
}, 420000)
