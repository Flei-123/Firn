'use strict'
// The cases of the "support" gate: put every block item on something that holds it, take that away (or one half of the block
// itself) and compare what is left and what dropped.
const { DIRS, STACKS_UP, placeable, random, click, FLOOR, ceilingSteps } = require('./case_kit.cjs')

// The ground an item needs; anything not listed stands on stone. Both servers get the same clicks, so a wrong guess only
// makes a case less interesting.
const GROUND = [
  [/^cactus$/, 'sand'],
  [/(_seeds|^carrot|^potato|pitcher_pod)$/, 'farmland'],
  [/(mushroom)$/, 'mycelium'],
  [/(fungus|roots|sprouts)$/, 'crimson_nylium'],
  [/^nether_wart$/, 'soul_sand'],
  [/^chorus_/, 'end_stone'],
  [/(sapling|propagule|flower|tulip|poppy|dandelion|grass$|fern|bush$|orchid|allium|bluet|daisy|lily_of|_rose|lilac|peony|azalea|petals|bamboo|dripleaf)/, 'dirt'],
]
const groundOf = (item) => (GROUND.find(([pattern]) => pattern.test(item)) || [null, 'stone'])[1]
// Ticks given to delayed breaking: a column of two falls within a few.
const SETTLE = { kind: 'wait', ticks: 8 }
const dig = (at) => ({ kind: 'dig', at })

const onTop = (item, r) => [FLOOR(groundOf(item), 0, 0, r), click(item, [0, 0, 0], 1, r, { pitch: 30 + r() * 60 })]

function standing(item, r) { return [...onTop(item, r), dig([0, 0, 0]), SETTLE] }

function hanging(item, r) {
  const face = 2 + Math.floor(r() * 4)
  const [dx, , dz] = DIRS[face]
  return [FLOOR('stone', -dx, -dz, r), click('stone', [-dx, 0, -dz], 1, r), click(item, [-dx, 1, -dz], face, r, { pitch: r() * 50 - 10 }),
    dig([-dx, 1, -dz]), SETTLE]
}

function under(item, r) { return [...ceilingSteps(r), click(item, [0, 2, 0], 0, r, { pitch: -20 - r() * 60 }), dig([0, 2, 0]), SETTLE] }

// A second one on top, then the lower one goes. The second click is sneaked, so doors and signs are not used instead.
function column(item, r) {
  const second = click(item, [0, 1, 0], 1, r, { pitch: 40 + r() * 45 })
  const sneaked = STACKS_UP.test(item) ? [second] : [{ kind: 'sneak', on: true }, second, { kind: 'sneak', on: false }]
  return [...onTop(item, r), ...sneaked, dig([0, 1, 0]), SETTLE]
}

// Break the upper half of a two-high block: the lower one must not drop in creative.
function upper(item, r) { return [...onTop(item, r), dig([0, 2, 0]), SETTLE] }

const TWO_HIGH = /(_door$|^sunflower|^lilac|^rose_bush|^peony|^tall_grass|^large_fern|^small_dripleaf|_bed$)/

function buildCases(data, filter) {
  const cases = []
  const items = placeable(data).filter((n) => !filter || filter.test(n))
  items.forEach((item, i) => {
    const add = (scene, make, n) => cases.push({ item, scene, steps: make(item, random(i * 37 + n)) })
    add('standing', standing, 1)
    add('hanging', hanging, 2)
    add('under', under, 3)
    add('column', column, 4)
    if (TWO_HIGH.test(item)) add('upper', upper, 5)
  })
  return cases
}

module.exports = { buildCases }
