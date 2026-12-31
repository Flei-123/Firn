'use strict'
// Random ticks, tools and bone meal. Only outcomes that do not depend on the dice are built.
const { startBot } = require('./rs_bot_common.cjs')

const set = (b, x, y, z, state) => b.command(`setblock ~${x} ~${y} ~${z} ${state}`)

function toolScene(b) {
  set(b, 0, -1, 2, 'coarse_dirt')
  set(b, -1, 0, 2, 'oak_log[axis=x]')
  set(b, -2, 0, 2, 'exposed_copper')
  set(b, -3, 0, 2, 'waxed_copper_block')
  set(b, -1, 0, -2, 'campfire')
  set(b, 0, -1, -3, 'farmland')
  set(b, 0, 0, -3, 'wheat[age=6]')
  set(b, 2, -1, -3, 'farmland')
  set(b, 2, 0, -3, 'torchflower_crop[age=1]')
  set(b, -2, 0, -3, 'sweet_berry_bush[age=1]')
}

// Doors, gates, cake and cauldrons stand behind the bot, within reach.
function useScene(b) {
  set(b, -3, 0, 0, 'oak_door[half=lower,facing=east]')
  set(b, -3, 1, 0, 'oak_door[half=upper,facing=east]')
  set(b, -3, 0, -1, 'oak_trapdoor')
  set(b, -3, 0, 1, 'oak_fence_gate[facing=west]')
  set(b, -2, 0, 1, 'cake')
  set(b, -2, 0, -1, 'cauldron')
  set(b, 2, 0, 0, 'lava_cauldron')
  set(b, 2, 0, 1, 'daylight_detector')
  set(b, 3, 0, 3, 'oak_fence_gate')
  set(b, 4, 0, 3, 'redstone_block')
  set(b, -4, 0, 3, 'oak_trapdoor')
  set(b, -5, 0, 3, 'redstone_block')
}

function uses(b) {
  b.act('U0', 'stick', -3, 0, 0)
  b.act('U1', 'stick', -3, 0, -1)
  b.act('U2', 'stick', -3, 0, 1)
  b.act('U3', 'stick', -2, 0, 1)
  b.act('U4', 'water_bucket', -2, 0, -1)
  b.act('U5', 'bucket', 2, 0, 0)
  b.act('U6', 'stick', 2, 0, 1)
}

// Pistons facing east in rows of their own; the redstone block behind each one is set later.
function pistonScene(b) {
  const row = (z, piston, ...blocks) => {
    set(b, -5, 1, z, `${piston}[facing=east]`)
    blocks.forEach((s, i) => set(b, -4 + i, 1, z, s))
  }
  row(-6, 'piston', 'stone', 'cobblestone')
  row(-8, 'sticky_piston', 'stone')
  row(-10, 'sticky_piston', 'slime_block', 'dirt')
  set(b, -4, 2, -10, 'glass')
  row(-12, 'piston', ...Array(13).fill('stone'))
  row(-14, 'piston', 'stone', 'torch')
  row(-16, 'sticky_piston', 'slime_block')
  set(b, -4, 2, -16, 'honey_block')
  row(-18, 'piston', 'obsidian')
}

const PISTON_ROWS = [-6, -8, -10, -12, -14, -16, -18]
const BACK_ROWS = [-8, -10, -16]

function pistons(b) {
  for (const z of PISTON_ROWS) b.actCommand(`P${z}`, `setblock ~-6 ~1 ~${z} redstone_block`)
  for (const z of BACK_ROWS) b.actCommand(`Q${z}`, `setblock ~-6 ~1 ~${z} air`)
}

function tickScene(b) {
  set(b, 3, -1, 6, 'water')
  set(b, 2, -1, 6, 'farmland')
  set(b, 2, 0, 6, 'wheat')
  set(b, 4, -1, 6, 'farmland')
  set(b, 4, 0, 6, 'beetroots')
  set(b, 3, -1, 7, 'farmland')
  set(b, 3, 0, 7, 'carrots')
  set(b, 3, -1, 5, 'farmland')
  set(b, -9, -1, 0, 'farmland')
  set(b, 9, -1, 0, 'water')
  set(b, 10, 0, 0, 'sugar_cane')
  set(b, -6, -1, 6, 'sand')
  set(b, -6, 0, 6, 'cactus')
  set(b, -6, -1, -6, 'soul_sand')
  set(b, -6, 0, -6, 'nether_wart')
  set(b, -3, 0, -7, 'sweet_berry_bush')
  set(b, -3, 3, 9, 'oak_leaves[persistent=false,distance=7]')
  set(b, 0, 3, 9, 'oak_leaves[persistent=true,distance=7]')
  set(b, 7, -1, 7, 'dirt')
  set(b, 7, 0, -7, 'stone')
  b.command('fill ~10 ~-1 ~-7 ~12 ~-1 ~-5 mycelium')
  set(b, 11, -1, -6, 'dirt')
  // Far enough that the melted water reaches nothing else.
  set(b, 0, 0, 20, 'ice')
  set(b, 1, 0, 20, 'glowstone')
  // The wall lets no lamp light in, however near the lamp is.
  b.command('fill ~5 ~0 ~19 ~7 ~2 ~21 stone')
  set(b, 6, 1, 20, 'ice')
  set(b, 8, 1, 20, 'glowstone')
  set(b, 6, 0, 11, 'snow')
  set(b, 7, 0, 11, 'glowstone')
  // Wet soil and a head start: on dry farmland vanilla itself misses the fruit in one run out of five.
  // Six blocks away from the dry farmland, whose water reach is four.
  set(b, -12, -1, -6, 'water')
  set(b, -11, -1, -6, 'farmland[moisture=7]')
  set(b, -11, 0, -6, 'pumpkin_stem[age=3]')
  b.command('fill ~-10 ~0 ~10 ~-10 ~3 ~10 stone')
  set(b, -10, 3, 11, 'vine[north=true]')
}

startBot((b) => {
  b.command('gamerule randomTickSpeed 0')
  b.command('gamerule doTileDrops false')
  b.command('gamerule doWeatherCycle false')
  b.command('gamerule doDaylightCycle false')
  b.command('time set noon')
  toolScene(b)
  useScene(b)
  pistonScene(b)
  b.look(0, 60)
  b.wait(1000)
  b.act('T0', 'wooden_hoe', 1, -1, 2)
  b.act('T1', 'wooden_hoe', 0, -1, 2)
  b.act('T2', 'wooden_axe', -1, 0, 2)
  b.act('T3', 'wooden_axe', -2, 0, 2)
  b.act('T4', 'wooden_axe', -3, 0, 2)
  b.act('T5', 'wooden_shovel', 1, -1, -2)
  b.act('T6', 'wooden_shovel', -1, 0, -2)
  b.act('T7', 'bone_meal', 0, 0, -3)
  b.act('T8', 'bone_meal', 2, 0, -3)
  b.act('T9', 'bone_meal', -2, 0, -3)
  uses(b)
  pistons(b)
  tickScene(b)
  b.actCommand('TICK', 'gamerule randomTickSpeed 300')
}, { gap: 800, tail: 90000 })
