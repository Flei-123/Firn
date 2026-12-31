'use strict'
// What each plant must become: shared by the bot and the checker of `rs_run.sh grow`.
const ONE = [[0, 0]]
const FOUR = [[0, 0], [1, 0], [0, 1], [1, 1]]
const SPOT = { x: 0, y: 0, z: 3 }

const tree = (name, plant, plants, wood, leaves, extra) =>
  ({ name, plant, plants, trunk: `${wood}_log`, core: [`${wood}_log`, `${leaves}_leaves`], base: plants.length, ...extra })

const CASES = [
  tree('oak', 'oak_sapling', ONE, 'oak', 'oak'),
  tree('birch', 'birch_sapling', ONE, 'birch', 'birch'),
  tree('spruce', 'spruce_sapling', ONE, 'spruce', 'spruce'),
  tree('mega spruce', 'spruce_sapling', FOUR, 'spruce', 'spruce'),
  tree('jungle', 'jungle_sapling', ONE, 'jungle', 'jungle'),
  tree('mega jungle', 'jungle_sapling', FOUR, 'jungle', 'jungle'),
  tree('dark oak square', 'dark_oak_sapling', FOUR, 'dark_oak', 'dark_oak'),
  { name: 'single dark oak stays', plant: 'dark_oak_sapling', plants: ONE, stays: true },
  tree('acacia', 'acacia_sapling', ONE, 'acacia', 'acacia'),
  tree('cherry', 'cherry_sapling', ONE, 'cherry', 'cherry'),
  tree('mangrove', 'mangrove_propagule', ONE, 'mangrove', 'mangrove', { base: 0 }),
  tree('azalea', 'azalea', ONE, 'oak', 'azalea'),
  { name: 'brown mushroom', plant: 'brown_mushroom', plants: ONE, ground: 'mycelium', trunk: 'mushroom_stem', core: ['mushroom_stem', 'brown_mushroom_block'], base: 1 },
  { name: 'red mushroom', plant: 'red_mushroom', plants: ONE, ground: 'mycelium', trunk: 'mushroom_stem', core: ['mushroom_stem', 'red_mushroom_block'], base: 1 },
  { name: 'crimson fungus', plant: 'crimson_fungus', plants: ONE, ground: 'crimson_nylium', trunk: 'crimson_stem', core: ['crimson_stem', 'nether_wart_block'] },
  { name: 'warped fungus', plant: 'warped_fungus', plants: ONE, ground: 'warped_nylium', trunk: 'warped_stem', core: ['warped_stem', 'warped_wart_block'] },
  { name: 'fungus off its nylium stays', plant: 'crimson_fungus', plants: ONE, ground: 'warped_nylium', stays: true },
  { name: 'oak under a low roof stays', plant: 'oak_sapling', plants: ONE, roof: 2, stays: true },
]

module.exports = { CASES, SPOT }
