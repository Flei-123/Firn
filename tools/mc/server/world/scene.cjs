// SPDX-License-Identifier: MPL-2.0
// Where the parts of the weather scene stand, relative to the bot; shared by the bot and the checker.
'use strict'

module.exports = {
  OPEN_POOL: { x: [-12, -5], z: [4, 11] },
  COVERED_POOL: { x: [5, 8], z: [4, 7] },
  LIT_POOL: { x: [5, 6], z: [11, 12] },
  LAMP: { x: 7, z: 11 },
  CAULDRONS: { x: [-7, 8], z: [-14, -7] },
  DRIPS: [{ x: -2, z: -3, fluid: 'water' }, { x: 3, z: -3, fluid: 'lava' }],
}
