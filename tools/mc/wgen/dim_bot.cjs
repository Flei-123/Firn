'use strict'
const path = require('path')
const root = process.env.MCBOT_MODULES || '/root/firn/tools/mcserver/node_modules'
const mc = require(path.join(root, 'minecraft-protocol'))
const { ServerClock } = require('../botlib/server_clock.cjs')
const { Arrivals } = require('../botlib/arrivals.cjs')
const { runDimScript } = require('./dim_script.cjs')
const GIVE_UP_MS = 900000
const clock = new ServerClock()
const arrivals = new Arrivals(clock)
const [host, portArg] = process.argv.slice(2)
const out = { events: [], chunks: {}, errors: [] }
let current = 'login'
const client = mc.createClient({ host, port: parseInt(portArg, 10), username: 'DimBot', version: '1.20.1', auth: 'offline', hideErrors: true })
client.on('error', (e) => out.errors.push(String(e.message)))
client.on('kick_disconnect', (p) => out.errors.push('kick ' + JSON.stringify(p)))
client.on('system_chat', (p) => out.events.push('chat ' + JSON.stringify(p.content).slice(0, 160)))
client.on('login', (p) => { current = p.worldName; out.events.push('login ' + p.worldName) })
client.on('respawn', (p) => { current = p.worldName; arrivals.respawn(); out.events.push('respawn ' + p.worldName) })
client.on('update_time', () => clock.beat())
client.on('map_chunk', () => { out.chunks[current] = (out.chunks[current] || 0) + 1 })
client.on('position', (d) => {
  arrivals.position()
  out.events.push(`position ${current} ${d.x} ${d.y} ${d.z}`)
  client.write('teleport_confirm', { teleportId: d.teleportId })
  client.write('position_look', { x: d.x, y: d.y, z: d.z, yaw: 0, pitch: 0, onGround: true })
  if (!out.started) { out.started = true; run() }
})
const command = (text) => client.write('chat_command', { command: text, timestamp: BigInt(Date.now()), salt: 0n, argumentSignatures: [], messageCount: 0, acknowledged: Buffer.alloc(3) })
async function run() {
  try {
    await runDimScript({ clock, arrivals, send: command, dimension: () => current, chunks: () => out.chunks[current] || 0 })
  } catch (e) { out.errors.push(String(e)) }
  finish()
}
function finish() {
  out.final = current
  console.log(JSON.stringify(out))
  try { client.end('bye') } catch (e) {}
  setTimeout(() => process.exit(0), 300)
}
setTimeout(() => { out.errors.push('bot gave up'); finish() }, GIVE_UP_MS)
