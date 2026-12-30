// SPDX-License-Identifier: MPL-2.0
// Core of block placement and support for BOX_BOT in box_run.sh: unlike bot_place.cjs it uses the box wires, so it also speaks protocol 777.
'use strict'
const { api, sleep } = require('./box_api.cjs')
const { startBot } = require(`./box_wire${process.env.BOX_PROTOCOL || '763'}.cjs`)

const DOWN = -1
const [UP, SOUTH, WEST, EAST] = [1, 3, 4, 5]
const HAND = 36

// put: held item, clicked cell, clicked face. dig: cell. see: cells whose state is the observation.
const put = (item, x, y, z, face = UP) => ({ item, at: [x, y, z], face })
const dig = (x, y, z) => ({ at: [x, y, z] })
const CASES = [
  { name: 'stairs', steps: [put('oak_stairs', 2, DOWN, -2)], see: [[2, 0, -2]] },
  { name: 'double_slab', steps: [put('oak_slab', 2, DOWN, 0), put('oak_slab', 2, 0, 0)], see: [[2, 0, 0]] },
  { name: 'wall_torch', steps: [put('stone', 3, DOWN, 2), put('torch', 3, 0, 2, WEST)], see: [[2, 0, 2]] },
  { name: 'side_log', steps: [put('stone', -3, DOWN, -2), put('oak_log', -3, 0, -2, EAST)], see: [[-2, 0, -2]] },
  { name: 'ladder', steps: [put('ladder', -3, 0, -2, SOUTH)], see: [[-3, 0, -1]] },
  { name: 'door', steps: [put('oak_door', -2, DOWN, 0)], see: [[-2, 0, 0], [-2, 1, 0]] },
  { name: 'bed', steps: [put('red_bed', 0, DOWN, -3)], see: [[0, 0, -3], [0, 0, -2]] },
  { name: 'fences', steps: [put('oak_fence', -2, DOWN, 2), put('oak_fence', -1, DOWN, 2)], see: [[-2, 0, 2], [-1, 0, 2]] },
  { name: 'walls', steps: [put('cobblestone_wall', 0, DOWN, 3), put('cobblestone_wall', 1, DOWN, 3)], see: [[0, 0, 3], [1, 0, 3]] },
  { name: 'torch_loses_wall', steps: [dig(3, 0, 2)], see: [[2, 0, 2]] },
  { name: 'door_loses_floor', steps: [dig(-2, DOWN, 0)], see: [[-2, 0, 0], [-2, 1, 0]] },
  { name: 'sand_falls', steps: [put('stone', 3, DOWN, -1), put('sand', 3, 0, -1), dig(3, 0, -1)], see: [[3, 0, -1], [3, 1, -1]] },
]

async function step(a, s) {
  if (!s.item) return a.dig(...s.at)
  await a.give(HAND, s.item, 1)
  await a.hold(HAND)
  await a.use(...s.at, s.face)
}

async function main() {
  const bot = await startBot('BoxBot')
  const a = api(bot)
  const out = {}
  for (const c of CASES) {
    for (const s of c.steps) await step(a, s)
    await sleep(600)
    out[c.name] = c.see.map((cell) => a.block(...cell)).join(' ')
  }
  out.errors = bot.w.errors
  console.log(JSON.stringify(out, null, 1))
  process.exit(0)
}

main().catch((e) => { console.error(e); process.exit(1) })
