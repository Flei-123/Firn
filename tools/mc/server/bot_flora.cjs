'use strict'
// Chain plants, bamboo, budding amethyst and copper: given long enough, every scene ends the same way (check_flora.cjs).
const { startBot } = require('./rs_bot_common.cjs')

const at = (x, y, z) => `~${x} ~${y} ~${z}`

startBot((b) => {
  const set = (x, y, z, state) => b.command(`setblock ${at(x, y, z)} ${state}`)
  const fill = (x1, y1, z1, x2, y2, z2, state) => b.command(`fill ${at(x1, y1, z1)} ${at(x2, y2, z2)} ${state}`)
  b.command('gamerule randomTickSpeed 0')
  b.command('gamerule doTileDrops false')
  b.command('gamerule doWeatherCycle false')
  b.command('gamerule doDaylightCycle false')
  b.command('time set noon')

  // Bone meal, within reach.
  set(-2, 0, 2, 'bamboo_sapling')
  set(0, 3, 2, 'stone')
  set(0, 2, 2, 'cave_vines')
  set(2, 0, 2, 'twisting_vines')
  b.wait(500)
  b.put('bone_meal', -2, 0, 2, 1)
  b.put('bone_meal', 0, 2, 2, 1)
  b.put('bone_meal', 2, 0, 2, 1)
  b.wait(500)
  b.mark('FED')

  // Kelp in a water column of four.
  fill(-9, 0, 7, -7, 3, 9, 'glass')
  fill(-8, 0, 8, -8, 3, 8, 'water')
  set(-8, 0, 8, 'kelp')
  set(-4, 0, 8, 'dirt')
  set(-4, 1, 8, 'bamboo_sapling')
  set(0, 0, 8, 'netherrack')
  set(0, 1, 8, 'twisting_vines')
  set(4, 6, 8, 'netherrack')
  set(4, 5, 8, 'weeping_vines')
  set(8, 1, 8, 'budding_amethyst')
  set(-8, 0, 16, 'copper_block')
  set(0, 0, 16, 'waxed_copper_block')
  set(8, 0, 16, 'cut_copper_stairs[facing=east]')
  b.command('gamerule randomTickSpeed 1000')
  b.wait(120000)
  b.command('gamerule randomTickSpeed 0')
  b.mark('END')
}, { tail: 500 })
