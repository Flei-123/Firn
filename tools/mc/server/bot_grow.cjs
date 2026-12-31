'use strict'
// Plants are bone-mealed until they grow, one case after the other on the same spot.
const { startBot } = require('./rs_bot_common.cjs')
const { CASES, SPOT } = require('./grow_cases.cjs')

// Far more than a sapling needs at 45 % per use and two stages.
const FEEDS = 30

startBot((b) => {
  b.command('gamerule randomTickSpeed 0')
  b.command('gamerule doTileDrops false')
  b.command('gamerule doWeatherCycle false')
  b.command('gamerule doDaylightCycle false')
  b.command('time set noon')
  const at = (dx, dy, dz) => `~${SPOT.x + dx} ~${SPOT.y + dy} ~${SPOT.z + dz}`
  CASES.forEach((c, i) => {
    b.actCommand(`C${i}`, `fill ${at(-12, 0, -3)} ${at(12, 31, 18)} air`)
    b.actCommand(`G${i}`, `fill ${at(-3, -1, -3)} ${at(4, -1, 4)} ${c.ground || 'grass_block'}`)
    if (c.roof) b.actCommand(`R${i}`, `fill ${at(-2, c.roof, -2)} ${at(2, c.roof, 2)} stone`)
    for (const [dx, dz] of c.plants) b.actCommand(`P${i}`, `setblock ${at(dx, 0, dz)} ${c.plant}`)
    for (let n = 0; n < FEEDS; n++) b.act(`F${i}`, 'bone_meal', SPOT.x, SPOT.y, SPOT.z)
    b.actCommand(`E${i}`, 'gamerule randomTickSpeed 0')
  })
}, { gap: 100, tail: 2000 })
