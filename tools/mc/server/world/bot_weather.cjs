// SPDX-License-Identifier: MPL-2.0
// Scene of weather_run.sh: stalactites over cauldrons, then rain over pools, open ground and a field of cauldrons.
'use strict'
const { startBot } = require('../rs_bot_common.cjs')
const { CAULDRONS, OPEN_POOL, COVERED_POOL, LIT_POOL, LAMP, DRIPS } = require('./scene.cjs')

const DRIP_MS = 40000
const RAIN_MS = 170000

const fill = (b, [x1, x2], y, [z1, z2], block) => b.command(`fill ~${x1} ~${y} ~${z1} ~${x2} ~${y} ~${z2} ${block}`)
const set = (b, x, y, z, block) => b.command(`setblock ~${x} ~${y} ~${z} ${block}`)

function stalactite(b, { x, z, fluid }) {
  fill(b, [x - 1, x + 1], 5, [z - 1, z + 1], 'stone')
  set(b, x, 4, z, 'stone')
  set(b, x, 5, z, fluid)
  set(b, x, 3, z, 'pointed_dripstone[vertical_direction=down,thickness=tip]')
  set(b, x, 0, z, 'cauldron')
}

startBot((b) => {
  b.command('gamerule randomTickSpeed 0')
  b.command('gamerule doWeatherCycle false')
  b.command('gamerule doDaylightCycle false')
  b.command('gamerule doFireTick false')
  b.command('gamerule snowAccumulationHeight 2')
  b.command('time set noon')
  b.command('weather clear')
  for (const drip of DRIPS) stalactite(b, drip)
  fill(b, OPEN_POOL.x, -1, OPEN_POOL.z, 'water')
  fill(b, COVERED_POOL.x, -1, COVERED_POOL.z, 'water')
  fill(b, COVERED_POOL.x, 1, COVERED_POOL.z, 'glass')
  fill(b, LIT_POOL.x, -1, LIT_POOL.z, 'water')
  set(b, LAMP.x, 0, LAMP.z, 'glowstone')
  fill(b, CAULDRONS.x, 0, CAULDRONS.z, 'cauldron')
  b.actCommand('DRIP', 'gamerule randomTickSpeed 1000')
  b.actCommand('STILL', 'gamerule randomTickSpeed 0')
  b.actCommand('RAIN', 'weather rain 1000000')
}, { gap: DRIP_MS, tail: RAIN_MS })
