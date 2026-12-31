'use strict'
// Runs the mob behaviour scenarios on one server and prints the measurements. `node bot_mobai.cjs host port [scenario ...]`.
const { run } = require('./mob_kit.cjs')
const combat = require('./mobai_combat.cjs')
const life = require('./mobai_life.cjs')
const selectors = require('./mobai_select.cjs')
const kinds = require('./mobai_species.cjs')

const wanted = process.argv.slice(4)
const takes = (name) => wanted.length === 0 || wanted.includes(name)

run(async (bot, facts) => {
  await bot.cmd('gamerule doMobSpawning false')
  await bot.cmd('gamerule doDaylightCycle false')
  await bot.cmd('time set midnight')
  await bot.cmd('kill @e[type=!player]', 1000)
  const eggs = takes('eggs') ? await life.eggStart(bot) : null
  const steps = { ...combat, breed: life.breed, tempt: life.tempt, follow: life.follow, fall: life.fall, hazards: life.hazards, cooked: life.cooked, sun: life.sun, bite: life.bite, select: selectors.select, unload: selectors.unload, species: kinds.species }
  for (const [name, step] of Object.entries(steps)) {
    if (!takes(name)) continue
    // One broken scenario must not hide the results of the others.
    try { await step(bot, facts) } catch (e) { facts['error_' + name] = String(e.stack) }
  }
  if (eggs) await life.eggEnd(bot, facts, eggs)
}, 900000)
