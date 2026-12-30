// SPDX-License-Identifier: MPL-2.0
// Survival mining for the container gate: which stacks a block gives with which tool. Only cases without chance, so two servers can be compared.
'use strict'
const { sleep } = require('./box_api.cjs')

const BLOCK_SLOT = 36
const TOOL_SLOT = 37
// A spot no other scenario of the gate builds on.
const SPOT = [2, 0, 1]
const ATTEMPTS = 4
const silk = { enchantments: [['silk_touch', 1]] }

// [block, tool (null = bare hand), tool tag, milliseconds vanilla needs at least]
const CASES = [
  ['stone', null, null, 8000], ['stone', 'wooden_pickaxe', null, 1600], ['stone', 'iron_pickaxe', silk, 800],
  ['iron_ore', 'wooden_pickaxe', null, 8000], ['iron_ore', 'stone_pickaxe', null, 1600], ['diamond_ore', 'iron_pickaxe', null, 1200],
  ['glass', null, null, 900], ['glass', 'iron_pickaxe', silk, 900],
  ['grass_block', null, null, 1400], ['grass_block', 'iron_pickaxe', silk, 1400],
  ['bookshelf', null, null, 2800], ['clay', null, null, 1400],
  ['snow_block', null, null, 1600], ['snow_block', 'wooden_shovel', null, 700],
  ['oak_leaves', 'shears', null, 700], ['cobweb', 'shears', null, 900],
  ['ender_chest', 'iron_pickaxe', null, 6500], ['ender_chest', 'iron_pickaxe', silk, 6500],
]

async function mine(a, bot, [block, tool, tag, wait]) {
  await a.give(BLOCK_SLOT, block, 1)
  await a.give(TOOL_SLOT, tool, 1, tag || undefined)
  await a.hold(BLOCK_SLOT)
  await a.use(SPOT[0], SPOT[1] - 1, SPOT[2])
  // A loaded server reports the block late. Only its name is compared: the state properties are placement's business.
  for (let i = 0; i < 50 && !a.block(...SPOT).startsWith(block); i++) await sleep(100)
  const placed = a.block(...SPOT).split('[')[0]
  // Both servers missing the same placement would compare equal, so it is an error of its own.
  if (placed !== block) bot.w.errors.push(`${block} was not placed, the spot holds ${placed}`)
  await a.command('gamemode survival')
  await a.hold(TOOL_SLOT)
  bot.w.drops.clear()
  // A lagging vanilla server counts fewer ticks than the wall clock and keeps the block: dig again, holding longer.
  for (let attempt = 1; attempt <= ATTEMPTS && a.block(...SPOT) !== 'air'; attempt++) {
    await a.mine(...SPOT, wait * attempt)
    for (let i = 0; i < 50 && a.block(...SPOT) !== 'air'; i++) await sleep(100)
  }
  await sleep(500)
  const drops = [...bot.w.drops.values()].map((d) => `${d.name}*${d.n}`).sort().join(' ')
  const seen = { placed, after: a.block(...SPOT), drops }
  await a.command('gamemode creative')
  // Let the player's surroundings settle so no drop of this case is counted in the next one.
  await sleep(300)
  return seen
}

async function drops(a, bot, out) {
  for (const c of CASES) out[`drop_${c[0]}_${c[1] || 'hand'}${c[2] ? '_silk' : ''}`] = await mine(a, bot, c)
}

module.exports = { drops }
