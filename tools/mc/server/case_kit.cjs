'use strict'
// What the case lists of the block gates share. Positions are relative to the cell; y 0 is the first air above the flat ground.

// Items that place a block of another name.
const RENAMED = ['wheat_seeds', 'beetroot_seeds', 'melon_seeds', 'pumpkin_seeds', 'torchflower_seeds', 'pitcher_pod', 'carrot', 'potato',
  'sweet_berries', 'glow_berries', 'cocoa_beans', 'string', 'redstone']
// Clicking one of these with itself adds to the block instead of opening it.
const STACKS_UP = /(_slab|_candle$|^candle$|sea_pickle|turtle_egg|pink_petals|^snow$|vine|glow_lichen|sculk_vein)/

const DIRS = { 2: [0, 0, -1], 3: [0, 0, 1], 4: [-1, 0, 0], 5: [1, 0, 0] }

function placeable(data) {
  return data.itemsArray.filter((i) => (data.blocksByName[i.name] && i.name !== 'air') || RENAMED.includes(i.name)).map((i) => i.name)
}

// Small seeded generator so both servers get the same clicks.
function random(seed) {
  let a = seed >>> 0
  return () => {
    a = (a + 0x6d2b79f5) >>> 0
    let t = a
    t = Math.imul(t ^ (t >>> 15), t | 1)
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61)
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296
  }
}

const click = (item, at, face, r, extra) => ({ kind: 'click', item, at, face, cursor: cursorOn(face, r), yaw: r() * 360 - 180, pitch: 0, ...extra })

function cursorOn(face, r) {
  const c = [0.1 + r() * 0.8, 0.1 + r() * 0.8, 0.1 + r() * 0.8]
  const axis = face < 2 ? 1 : face < 4 ? 2 : 0
  c[axis] = face % 2
  return c
}

const FLOOR = (item, x, z, r) => click(item, [x, -1, z], 1, r, { pitch: 30 + r() * 60 })

// The six blocks of a stone wall or ceiling the next click can use.
function ceilingSteps(r) {
  return [FLOOR('stone', 0, -1, r), click('stone', [0, 0, -1], 1, r), click('stone', [0, 1, -1], 1, r), click('stone', [0, 2, -1], 3, r)]
}

module.exports = { DIRS, STACKS_UP, placeable, random, click, FLOOR, ceilingSteps }
