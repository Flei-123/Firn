'use strict'
// What the boss scenarios add to mob_kit: boss bars, block changes, block probes and the way into the End.

function bossBars(bot) {
  const bars = new Map()
  const log = []
  bot.client.on('boss_bar', (d) => {
    log.push(d)
    if (d.action === 0) bars.set(d.entityUUID, { ...d })
    else if (d.action === 1) bars.delete(d.entityUUID)
    else if (d.action === 2 && bars.has(d.entityUUID)) bars.get(d.entityUUID).health = d.health
  })
  return { log, first: () => [...bars.values()][0], count: () => bars.size }
}

// Every block the server changed after the chunk was sent, as "x,y,z" -> block name.
function blockChanges(bot) {
  const seen = new Map()
  const name = (state) => bot.data.blocksByStateId[state].name
  bot.client.on('block_change', (d) => seen.set(`${d.location.x},${d.location.y},${d.location.z}`, name(d.type)))
  bot.client.on('multi_block_change', (d) => {
    const c = d.chunkCoordinates
    for (const record of d.records) {
      const local = record % 4096
      const x = c.x * 16 + (local >> 8)
      const z = c.z * 16 + ((local >> 4) & 15)
      seen.set(`${x},${c.y * 16 + (local & 15)},${z}`, name(Math.floor(record / 4096)))
    }
  })
  return seen
}

// The heights in a column at which `block` stands. It turns them into barriers to find out, then puts them back.
async function probe(bot, changes, x, z, block, from = 40, to = 90) {
  for (let y = from; y <= to; y++) changes.delete(`${x},${y},${z}`)
  await bot.cmd(`execute in minecraft:the_end run fill ${x} ${from} ${z} ${x} ${to} ${z} minecraft:barrier replace minecraft:${block}`, 600)
  const found = []
  for (let y = from; y <= to; y++) if (changes.get(`${x},${y},${z}`) === 'barrier') found.push(y)
  for (const y of found) await bot.cmd(`execute in minecraft:the_end run setblock ${x} ${y} ${z} minecraft:${block}`, 100)
  return found
}

async function enterEnd(bot, x = 0.5, y = 90, z = 30.5) {
  await bot.cmd(`execute in minecraft:the_end run tp ${bot.client.username} ${x} ${y} ${z}`, 500)
  await bot.ticks(40)
}

module.exports = { bossBars, blockChanges, probe, enterEnd }
