// A second player on the server: prints the skin parts and main hand it is shown for another player.
// Usage: node skin_observer.cjs <port>
const mc = require('minecraft-protocol')

const SKIN_PARTS_INDEX = 17
const MAIN_HAND_INDEX = 18
const client = mc.createClient({ host: '127.0.0.1', port: Number(process.argv[2]), username: 'Observer', version: '1.20.1', auth: 'offline' })
const players = new Map()

client.on('named_entity_spawn', (p) => players.set(p.entityId, { parts: 0, hand: 1 }))
client.on('entity_metadata', (p) => {
  const seen = players.get(p.entityId)
  if (!seen) return
  for (const entry of p.metadata) {
    if (entry.key === SKIN_PARTS_INDEX) seen.parts = entry.value
    if (entry.key === MAIN_HAND_INDEX) seen.hand = entry.value
  }
  console.log(`seen parts=${seen.parts} hand=${seen.hand}`)
})
client.on('position', (p) => client.write('teleport_confirm', { teleportId: p.teleportId }))
client.on('error', (e) => { console.error(`observer: ${e.message}`); process.exit(1) })
