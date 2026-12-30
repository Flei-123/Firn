'use strict'
// Fluid scenarios, far enough apart that they never meet. y 0 is the first free layer above the flat ground.
const { startBot } = require('./rs_bot_common.cjs')

const FLOOD_MS = 3500

function spreadAndDrain(b) {
  b.moveTo(0, 0, 0)
  b.put('torch', 4, -1, 3, 1)
  b.put('stone_slab', 2, -1, 2, 1)
  b.mark('spread')
  b.use('water_bucket', 3.5, 0, 0.5)
  b.wait(FLOOD_MS)
  b.mark('drain')
  b.use('bucket', 3.5, 0.5, 0.5)
  b.wait(FLOOD_MS + 1500)
}

function slopeAndFall(b) {
  b.moveTo(0, 0, 30)
  b.dig(1, -1, 32)
  for (const z of [28, 29]) b.put('stone', 3, z === 28 ? -1 : 0, 28, 1)
  b.put('stone', 3, 1, 28, 1)
  b.mark('slope')
  b.use('water_bucket', 3.5, 0, 32.5)
  b.wait(FLOOD_MS)
  b.mark('fall')
  b.use('water_bucket', 3.5, 3, 28.5)
  b.wait(FLOOD_MS)
}

function sourceBetween(b) {
  b.moveTo(30, 0, 0)
  b.dig(33, -1, 0)
  b.dig(33, -1, 1)
  b.dig(33, -1, 2)
  b.mark('source')
  b.use('water_bucket', 33.5, -1, 0.3)
  b.use('water_bucket', 33.5, -1, 2.3)
  b.wait(2500)
}

function lavaMeetsWater(b) {
  b.moveTo(30, 0, 30)
  b.mark('lava')
  b.use('lava_bucket', 33.5, 0, 30.5)
  b.wait(6500)
  b.mark('harden')
  b.use('water_bucket', 30.5, 0, 33.5)
  b.wait(FLOOD_MS)
}

// Sand on a torch-free pillar whose foot is taken away, gravel onto the ground, powder into water.
function gravity(b) {
  b.moveTo(-30, 0, 0)
  for (let y = -1; y < 3; y++) b.put('stone', -27, y, 0, 1)
  b.put('sand', -27, 3, 0, 1)
  b.put('gravel', -27, 4, 0, 1)
  b.mark('gravity')
  b.dig(-27, 3, 0)
  b.wait(1500)
  b.dig(-27, 2, 0)
  b.wait(1500)
  b.mark('powder')
  b.use('water_bucket', -26.5, 0, 3.5)
  b.wait(1500)
  b.put('white_concrete_powder', -28, -1, 3, 1)
  b.wait(1000)
}

startBot((b) => {
  gravity(b)
  spreadAndDrain(b)
  slopeAndFall(b)
  sourceBetween(b)
  lavaMeetsWater(b)
}, { limit: 60000 })
