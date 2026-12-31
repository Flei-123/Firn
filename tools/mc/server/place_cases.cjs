'use strict'
// The placement cases of the "place" gate: every block item in several situations, each in its own 4x4 cell. Positions are
// relative to the cell; y 0 is the first air above the flat ground.

const { DIRS, STACKS_UP, placeable, random, click, FLOOR, ceilingSteps } = require('./case_kit.cjs')

const STACKABLE = /(_slab|_candle|^candle|sea_pickle|turtle_egg|pink_petals|^snow$|chest|vine|glow_lichen|sculk_vein|scaffolding|_door|_bed)/
const WET = /(_slab|_stairs|_fence|_wall$|_pane|^iron_bars|_trapdoor|_sign$|chest|ladder|chain|lantern|candle|_coral|sea_pickle|seagrass|kelp|leaves|rail|dripleaf|campfire|_rod|lichen|amethyst|_bud|conduit|scaffolding|dripstone|barrier|_propagule|mangrove_roots)/

function floor(item, r) { return [FLOOR(item, 0, 0, r)] }

function wall(item, r) {
  const face = 2 + Math.floor(r() * 4)
  const [dx, , dz] = DIRS[face]
  return [FLOOR('stone', -dx, -dz, r), click('stone', [-dx, 0, -dz], 1, r), click(item, [-dx, 1, -dz], face, r, { pitch: r() * 50 - 10 })]
}

function ceiling(item, r) {
  return [...ceilingSteps(r), click(item, [0, 2, 0], 0, r, { pitch: -20 - r() * 60 })]
}

// A full block on one side, then the same item around and on top of itself. Clicks on a placed block are sneaked unless the
// item stacks into itself, so doors and chests are not opened (using blocks has its own gate).
function crowd(item, r) {
  const onPlaced = [click(item, [0, 0, 0], 1, r, { pitch: 40 + r() * 45 }), click(item, [1, 0, 0], 3, r, { pitch: r() * 60 })]
  const sneaked = STACKS_UP.test(item) ? onPlaced : [{ kind: 'sneak', on: true }, ...onPlaced, { kind: 'sneak', on: false }]
  return [FLOOR('stone', -1, 0, r), FLOOR(item, 0, 0, r), FLOOR(item, 1, 0, r), FLOOR(item, 0, 1, r), ...sneaked]
}

function water(item, r) {
  return [{ kind: 'dig', at: [0, -1, 0] }, { kind: 'pour', item: 'water_bucket' }, click(item, [0, -2, 0], 1, r, { pitch: 30 + r() * 60 })]
}

function sneaking(item, r) {
  return [FLOOR(item, 0, 0, r), { kind: 'sneak', on: true }, click(item, [0, 0, 0], 5, r, { pitch: r() * 50 }),
    click(item, [0, 0, 0], 1, r, { pitch: 40 + r() * 45 }), { kind: 'sneak', on: false }]
}

function buildCases(data, filter) {
  const cases = []
  const items = placeable(data).filter((n) => !filter || filter.test(n))
  items.forEach((item, i) => {
    const add = (scene, make, n) => cases.push({ item, scene, steps: make(item, random(i * 31 + n)) })
    add('floor', floor, 1)
    add('wall', wall, 2)
    add('ceiling', ceiling, 3)
    add('crowd', crowd, 4)
    if (WET.test(item)) add('water', water, 5)
    if (STACKABLE.test(item)) add('sneak', sneaking, 6)
  })
  return cases
}

module.exports = { buildCases }
