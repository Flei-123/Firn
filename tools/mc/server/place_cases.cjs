'use strict'
// The placement cases of the "place" gate: every block item in several situations, each in its own 4x4 cell. Positions are
// relative to the cell; y 0 is the first air above the flat ground.

// Items that place a block of another name.
const RENAMED = ['wheat_seeds', 'beetroot_seeds', 'melon_seeds', 'pumpkin_seeds', 'torchflower_seeds', 'pitcher_pod', 'carrot', 'potato',
  'sweet_berries', 'glow_berries', 'cocoa_beans', 'string', 'redstone']
const STACKABLE = /(_slab|_candle|^candle|sea_pickle|turtle_egg|pink_petals|^snow$|chest|vine|glow_lichen|sculk_vein|scaffolding|_door|_bed)/
const STACKS_UP = /(_slab|_candle$|^candle$|sea_pickle|turtle_egg|pink_petals|^snow$|vine|glow_lichen|sculk_vein)/
const WET = /(_slab|_stairs|_fence|_wall$|_pane|^iron_bars|_trapdoor|_sign$|chest|ladder|chain|lantern|candle|_coral|sea_pickle|seagrass|kelp|leaves|rail|dripleaf|campfire|_rod|lichen|amethyst|_bud|conduit|scaffolding|dripstone|barrier|_propagule|mangrove_roots)/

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

function floor(item, r) { return [FLOOR(item, 0, 0, r)] }

function wall(item, r) {
  const face = 2 + Math.floor(r() * 4)
  const [dx, , dz] = DIRS[face]
  return [FLOOR('stone', -dx, -dz, r), click('stone', [-dx, 0, -dz], 1, r), click(item, [-dx, 1, -dz], face, r, { pitch: r() * 50 - 10 })]
}

function ceiling(item, r) {
  return [FLOOR('stone', 0, -1, r), click('stone', [0, 0, -1], 1, r), click('stone', [0, 1, -1], 1, r), click('stone', [0, 2, -1], 3, r),
    click(item, [0, 2, 0], 0, r, { pitch: -20 - r() * 60 })]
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
