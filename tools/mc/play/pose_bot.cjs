'use strict'
// The second player of run_player_poses.sh: holds its place and takes a pose on request.
// `node pose_bot.cjs <port>`, one command per stdin line: fly | swim | stop | sleep x y z | spin
const path = require('path')
const readline = require('readline')
const root = process.env.MCBOT_MODULES || '/root/firn/tools/mcserver/node_modules'
const mc = require(path.join(root, 'minecraft-protocol'))

const NAME = 'Poser'
const TICK_MS = 50
const ACTION = { startSprint: 3, stopSprint: 4, startGliding: 8 }
const DIG_RELEASE_USE = 5
const TRIDENT_CHARGE_MS = 1000
const FACE_UP = 1

const client = mc.createClient({ host: '127.0.0.1', port: Number(process.argv[2]), username: NAME, version: '1.20.1', auth: 'offline' })
let self = 0
let at = null
let onGround = true
let sequence = 0

const act = (actionId) => client.write('entity_action', { entityId: self, actionId, jumpBoost: 0 })
const report = () => { if (at) client.write('position_look', { ...at, onGround }) }

client.on('login', (d) => { self = d.entityId })
client.on('position', (d) => {
  at = { x: d.x, y: d.y, z: d.z, yaw: d.yaw, pitch: d.pitch }
  client.write('teleport_confirm', { teleportId: d.teleportId })
  report()
})
client.on('error', (e) => { console.error(e.message); process.exit(1) })
client.on('end', () => process.exit(0))
setInterval(report, TICK_MS)

const commands = {
  fly: () => { onGround = false; report(); act(ACTION.startGliding) },
  swim: () => act(ACTION.startSprint),
  stop: () => { onGround = true; act(ACTION.stopSprint) },
  sleep: (x, y, z) => client.write('block_place', {
    hand: 0, location: { x: Number(x), y: Number(y), z: Number(z) }, direction: FACE_UP,
    cursorX: 0.5, cursorY: 0.5, cursorZ: 0.5, insideBlock: false, sequence: ++sequence,
  }),
  spin: () => {
    client.write('use_item', { hand: 0, sequence: ++sequence })
    setTimeout(() => client.write('block_dig', { status: DIG_RELEASE_USE, location: { x: 0, y: 0, z: 0 }, face: 0, sequence: 0 }), TRIDENT_CHARGE_MS)
  },
}

readline.createInterface({ input: process.stdin }).on('line', (line) => {
  const [name, ...args] = line.trim().split(' ')
  if (commands[name]) commands[name](...args)
})
