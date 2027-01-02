'use strict'
// Server side proof of the trade: kills the player and adds up what the server drops, then checks it against the offers of a
// level 1 mason (10 clay balls -> 1 emerald, 1 emerald -> 10 bricks). `node firn_trade_check.cjs host port player startCount`
const path = require('path')
const { runHelper, sleep, root, VERSION } = require('./firn_trade_helper.cjs')
const data = require(path.join(root, 'minecraft-data'))(VERSION)

const CLAY_PER_EMERALD = 10
const BRICKS_PER_EMERALD = 10
// Long enough for the drops to appear, short enough that nothing is picked up again by a respawned player.
const DROP_MS = 2500
const [host, port, player, start] = process.argv.slice(2)

function watchDrops(client) {
  const drops = new Map()
  client.on('entity_metadata', (packet) => {
    for (const entry of packet.metadata) {
      const item = entry.value
      if (item && item.present && item.itemCount) drops.set(packet.entityId, { name: data.items[item.itemId].name, count: item.itemCount })
    }
  })
  // Merged stacks: one entity grows, the other one goes.
  client.on('entity_destroy', (packet) => packet.entityIds.forEach((id) => drops.delete(id)))
  return drops
}

function isOneTrade(emeralds, clay, bricks) {
  const begin = Number(start)
  const soldClay = emeralds > begin && bricks === 0 && begin - clay === (emeralds - begin) * CLAY_PER_EMERALD
  const boughtBricks = emeralds < begin && clay === begin && bricks === (begin - emeralds) * BRICKS_PER_EMERALD
  return soldClay || boughtBricks
}

runHelper(host, port, 30000, async (client, position, command) => {
  await command('gamemode spectator @s')
  await command(`teleport @s ${player}`)
  const drops = watchDrops(client)
  await command(`kill ${player}`)
  await sleep(DROP_MS)
  const total = (name) => [...drops.values()].filter((d) => d.name === name).reduce((sum, d) => sum + d.count, 0)
  const [emeralds, clay, bricks] = [total('emerald'), total('clay_ball'), total('brick')]
  console.log(`  dropped by the server: emeralds=${emeralds} clay_balls=${clay} bricks=${bricks} (start ${start}/${start}/0)`)
  return isOneTrade(emeralds, clay, bricks)
})
