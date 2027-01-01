// SPDX-License-Identifier: MPL-2.0
// The cases of the ground stage: what is built (offsets from the case cell) and the height that gets clicked.
'use strict'

const plant = (name, x, z, block, ground) => ({
  name, x, z, click: 0, build: [[0, -1, 0, ground || 'grass_block'], [0, 0, 0, block]],
})

const MEAL = [
  plant('fern', -3, 2, 'fern'),
  plant('short grass', -1, 2, 'grass'),
  plant('petals', 1, 2, 'pink_petals[flower_amount=1]'),
  plant('pitcher', 3, 2, 'pitcher_crop[age=0]', 'farmland'),
  { name: 'cocoa', x: -3, z: -2, click: 0, build: [[0, 0, -1, 'jungle_log'], [0, 0, 0, 'cocoa[age=0,facing=north]']] },
  { name: 'rooted dirt', x: -1, z: -2, click: 1, build: [[0, 0, 0, 'air'], [0, 1, 0, 'rooted_dirt']] },
  { name: 'netherrack', x: 2, z: -2, click: 0, build: [[0, 0, 0, 'netherrack'], [1, 0, 0, 'crimson_nylium']] },
  { name: 'mangrove leaves', x: -3, z: 0, click: 2, build: [[0, 2, 0, 'mangrove_leaves[persistent=true]']] },
]

const BRUSH = { x: 2, z: 0 }

module.exports = { MEAL, BRUSH }
