'use strict'
// Surroundings: water, fire, lava, cactus, magma, a block in the face, campfire, berry bush, powder snow and the void.
const { run, NAME } = require('./vitals_bot.cjs')

// One scenario: build around the standing bot, wait, take the blocks away again.
async function stand(b, name, blocks, ms) {
  await b.mark(name)
  for (const [at, block] of blocks) await b.cmd(`setblock ${at} ${block}`, 50)
  await b.sleep(ms)
}

async function clear(b) {
  await b.cmd('fill ~-2 ~ ~-2 ~2 ~2 ~2 air', 200)
  await b.cmd('fill ~-2 ~-1 ~-2 ~2 ~-1 ~2 grass_block', 200)
  await b.reset()
}

async function drowning(b) {
  await b.mark('drown')
  await b.cmd('fill ~-1 ~ ~-1 ~1 ~1 ~1 water', 50)
  await b.sleep(17500)
  await clear(b)
}

// Burning hits every 20 ticks and so do the time packets: a settled mark would always fall on the same side of a hit.
async function burning(b) {
  b.watch('settle', false)
  await stand(b, 'fire', [['~ ~ ~', 'fire']], 1800)
  await b.mark('burns on')
  await b.cmd('setblock ~ ~ ~ air', 50)
  await b.sleep(3200)
  await b.mark('put out')
  await b.cmd('setblock ~ ~ ~ water', 50)
  await b.sleep(1500)
  b.watch('settle', true)
  await clear(b)
}

async function berries(b) {
  await b.mark('berry')
  await b.cmd('setblock ~ ~ ~ sweet_berry_bush[age=3]', 300)
  for (let i = 0; i < 6; i++) {
    await b.travel(i % 2 ? -0.2 : 0.2, 0, 0, { onGround: true })
    await b.sleep(200)
  }
  await clear(b)
}

run(async (b) => {
  b.watch('settle', true)
  await b.cmd('gamerule naturalRegeneration false')
  await b.cmd('gamerule doFireTick false')
  await b.reset()
  await drowning(b)
  await burning(b)
  await stand(b, 'lava', [['~ ~ ~', 'lava']], 700)
  await clear(b)
  await stand(b, 'cactus', [['~ ~-1 ~', 'sand'], ['~ ~ ~', 'cactus']], 1300)
  await clear(b)
  await stand(b, 'magma', [['~ ~-1 ~', 'magma_block']], 1300)
  await clear(b)
  await stand(b, 'in wall', [['~ ~1 ~', 'stone']], 1300)
  await clear(b)
  await stand(b, 'campfire', [['~ ~ ~', 'campfire']], 1300)
  await clear(b)
  await berries(b)
  // 140 ticks to freeze through, then a hit on the next 40th tick: waits long enough for at least one.
  await stand(b, 'powder snow', [['~ ~ ~', 'powder_snow']], 8800)
  await b.ticks(200)
  await clear(b)
  await b.mark('void')
  await b.cmd(`tp ${NAME} ~ -200 ~`, 1300)
  await b.reset()
}, 280000)
