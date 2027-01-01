// SPDX-License-Identifier: MPL-2.0
// Scene of `world_run.sh ground`: bone meal on single plants and grounds, brushing suspicious sand.
'use strict'
const { startBot } = require('../rs_bot_common.cjs')
const { MEAL, BRUSH } = require('./ground_scene.cjs')

const set = (b, x, y, z, block) => b.command(`setblock ~${x} ~${y} ~${z} ${block}`)

startBot((b) => {
  b.command('gamerule randomTickSpeed 0')
  b.command('gamerule doWeatherCycle false')
  b.command('gamerule doDaylightCycle false')
  b.command('time set noon')
  for (const c of MEAL) for (const [dx, dy, dz, block] of c.build) set(b, c.x + dx, dy, c.z + dz, block)
  set(b, BRUSH.x, 0, BRUSH.z, 'suspicious_sand')
  b.look(-90, 20)
  b.wait(1000)
  // A short touch first: the dust has to settle again before the real dig.
  b.act('BRUSH_SHORT', 'brush', BRUSH.x, 0, BRUSH.z)
  for (const c of MEAL) b.act(c.name, 'bone_meal', c.x, c.click, c.z)
  b.act('BRUSH', 'brush', BRUSH.x, 0, BRUSH.z)
}, { gap: 1200, tail: 20000 })
