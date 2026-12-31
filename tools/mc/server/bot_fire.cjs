'use strict'
// Fire. Every scene stands apart; only outcomes that do not depend on the dice are read (check_fire.cjs).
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

  b.command('gamerule doFireTick false')
  fill(-13, 0, -1, -11, 0, 1, 'white_wool')
  set(-12, 1, 0, 'fire')
  b.wait(12000)
  b.mark('OFF')
  b.command('gamerule doFireTick true')

  // Wool platform, lit on top.
  fill(-21, 0, -1, -19, 0, 1, 'white_wool')
  set(-20, 1, 0, 'fire')
  set(-8, 0, 8, 'fire') // on grass, no fuel
  set(-4, 0, 8, 'netherrack')
  set(-4, 1, 8, 'fire')
  set(0, 0, 8, 'soul_sand')
  set(0, 1, 8, 'soul_fire')
  set(4, 0, 8, 'soul_soil')
  set(4, 1, 8, 'soul_fire')
  set(8, 0, 8, 'netherrack')
  set(8, 1, 8, 'fire')
  set(12, 3, 8, 'fire') // nothing to hold on to
  // Lava in a stone basin under a wooden ceiling.
  fill(-11, 0, -11, -9, 0, -9, 'stone')
  set(-10, 0, -10, 'lava')
  fill(-12, 2, -12, -8, 2, -8, 'oak_planks')
  set(20, 0, 0, 'netherrack')
  set(20, 1, 0, 'fire')
  set(21, 1, 0, 'tnt')

  // Flint and steel and fire charges, within reach.
  set(2, -1, 2, 'stone')
  set(0, -1, 2, 'soul_soil')
  set(-2, 0, 2, 'campfire[lit=false]')
  set(-2, 0, -2, 'candle')
  set(2, -1, -2, 'stone')
  set(0, 2, -2, 'white_wool')
  b.wait(1000)
  b.put('flint_and_steel', 2, -1, 2, 1)
  b.put('flint_and_steel', 0, -1, 2, 1)
  b.put('flint_and_steel', -2, 0, 2, 1)
  b.put('flint_and_steel', -2, 0, -2, 1)
  b.put('fire_charge', 2, -1, -2, 1)
  b.put('flint_and_steel', 0, 2, -2, 0)
  b.wait(500)
  b.mark('LIT')

  set(4, 0, 8, 'air')
  set(8, 0, 8, 'air')
  b.command('gamerule randomTickSpeed 200')
  b.wait(90000)
  b.command('gamerule randomTickSpeed 0')
  b.mark('END')

  b.command('weather rain')
  b.wait(8000)
  for (let i = 0; i < 4; i++) {
    set(-8 + 3 * i, 0, 14, 'oak_planks')
    set(-8 + 3 * i, 1, 14, 'fire')
  }
  set(6, 0, 14, 'netherrack')
  set(6, 1, 14, 'fire')
  b.wait(30000)
  b.mark('RAIN')
  b.command('weather clear')
}, { gap: 200, tail: 500 })
