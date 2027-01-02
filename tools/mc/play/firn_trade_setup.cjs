'use strict'
// Op helper of run_firn_trade.sh: stocks the player and builds the mason's cell. The server knows neither /give nor
// `execute at`, so it drops the items on the player from creative mode and works with absolute coordinates.
// `node firn_trade_setup.cjs host port player startCount`
const path = require('path')
const { runHelper, sleep, root, VERSION, COMMAND_MS } = require('./firn_trade_helper.cjs')
const data = require(path.join(root, 'minecraft-data'))(VERSION)

const HIRE_MS = 40000
// Longer than the 40 tick pickup delay of a thrown stack.
const PICKUP_MS = 3000
const LIMIT_MS = 90000
const HOTBAR_SLOT = 36
const DROP_STACK = 3
const [host, port, player, start] = process.argv.slice(2)

async function setup(client, position, cmd) {
  await cmd('gamerule doDaylightCycle false')
  await cmd('gamerule doMobSpawning false')
  await cmd('gamemode creative @s')
  await cmd(`teleport @s ${player}`)
  const [x, y, z] = [Math.floor(position.x), Math.floor(position.y), Math.floor(position.z)]
  await cmd(`fill ${x - 3} ${y - 1} ${z - 3} ${x + 13} ${y - 1} ${z + 3} minecraft:stone`)
  await cmd(`fill ${x - 3} ${y} ${z - 3} ${x + 13} ${y + 3} ${z + 3} minecraft:air`)
  await cmd('kill @e[type=!player]')
  await cmd(`gamemode survival ${player}`)
  client.write('look', { yaw: 0, pitch: 90, onGround: true })
  for (const name of ['emerald', 'clay_ball']) {
    const item = { present: true, itemId: data.itemsByName[name].id, itemCount: Number(start) }
    client.write('set_creative_slot', { slot: HOTBAR_SLOT, item })
    await sleep(COMMAND_MS)
    client.write('block_dig', { status: DROP_STACK, location: { x: 0, y: 0, z: 0 }, face: 0, sequence: 0 })
    await sleep(COMMAND_MS)
  }
  // Gone before the delay ends, so only the player can collect, and out of the client's 6 block aim range.
  await cmd(`teleport @s ${x - 40} ${y} ${z}`)
  await sleep(PICKUP_MS)
  await cmd(`fill ${x + 9} ${y} ${z - 1} ${x + 11} ${y + 1} ${z + 1} minecraft:glass`)
  await cmd(`fill ${x + 10} ${y} ${z} ${x + 10} ${y + 1} ${z} minecraft:air`)
  await cmd(`setblock ${x + 11} ${y} ${z} minecraft:stonecutter`)
  // The client needs a clear line of sight over the front wall; the lid keeps the villager from jumping over it.
  await cmd(`setblock ${x + 9} ${y + 1} ${z} minecraft:air`)
  await cmd(`setblock ${x + 10} ${y + 2} ${z} minecraft:glass`)
  await cmd(`summon minecraft:villager ${x + 10.5} ${y} ${z + 0.5}`)
  // The player stays out of aim range until the villager has taken the job.
  await sleep(HIRE_MS)
  await cmd(`teleport ${player} ${x + 8.5} ${y} ${z + 0.5}`)
}

runHelper(host, port, LIMIT_MS, setup)
