'use strict'
// A crowd of walking 1.20.1 players. usage: crowd_bot.cjs <host> <port> <first index> <count> <seconds>
// Prints one JSON line every 5 s: players in the world, lost connections, tick rate from the world age the server sends.
// CROWD_STALL=1 instead joins one player that stops reading its socket and reports when the server drops it.
const path = require('path')
const root = process.env.MCBOT_MODULES || '/root/firn/tools/mcserver/node_modules'
const mc = require(path.join(root, 'minecraft-protocol'))

const [host, portArg, firstArg, countArg, secondsArg] = process.argv.slice(2)
const JOIN_GAP_MS = 150
const SPEED = 0.2 // blocks per client tick, about walking speed
const RADIUS = 8
const REPORT_MS = 5000
const bots = []
const ages = []
let columns = 0

function join (index, onPlay) {
  const client = mc.createClient({ host, port: Number(portArg), username: 'Crowd' + index, auth: 'offline', version: '1.20.1', hideErrors: true })
  const bot = { client, index, pos: null, ticks: 0, lost: false }
  client.on('map_chunk', () => { columns++ })
  client.on('end', () => { bot.lost = true })
  client.on('error', () => { bot.lost = true })
  client.on('position', (d) => {
    bot.pos = { x: d.x, y: d.y, z: d.z }
    client.write('teleport_confirm', { teleportId: d.teleportId })
    onPlay(bot)
  })
  return bot
}

function walk (bot) {
  if (bot.lost) return
  bot.ticks++
  const angle = bot.index * 2.399963 + bot.ticks * SPEED / RADIUS
  bot.pos.x += Math.cos(angle) * SPEED
  bot.pos.z += Math.sin(angle) * SPEED
  bot.client.write('position', { ...bot.pos, onGround: true })
}

function tickRate () {
  const recent = ages.filter(([at]) => at > Date.now() - 20000)
  if (recent.length < 2) return null
  const [first, last] = [recent[0], recent[recent.length - 1]]
  return Math.round((last[1] - first[1]) / (last[0] - first[0]) * 100000) / 100
}

if (process.env.CROWD_STALL) {
  const started = Date.now()
  const bot = join(firstArg, (self) => { self.client.socket.pause() })
  bot.client.socket.on('close', () => { console.log('stalled client dropped after ' + (Date.now() - started) + ' ms'); process.exit(0) })
  // A paused socket never reads the close; writing finds out that the server has gone.
  setInterval(() => { if (bot.pos) bot.client.write('position', { ...bot.pos, onGround: true }) }, 500)
} else {
  for (let i = 0; i < Number(countArg); i++) {
    setTimeout(() => {
      const bot = join(Number(firstArg) + i, (self) => {
        if (!self.timer) self.timer = setInterval(() => walk(self), 50)
      })
      if (i === 0) bot.client.on('update_time', (d) => ages.push([Date.now(), Number(BigInt.asIntN(64, (BigInt(d.age[0]) << 32n) | BigInt(d.age[1] >>> 0)))]))
      bots.push(bot)
    }, i * JOIN_GAP_MS)
  }
  setInterval(() => {
    console.log(JSON.stringify({ live: bots.filter((b) => b.pos && !b.lost).length, lost: bots.filter((b) => b.lost).length, columns, tps: tickRate() }))
  }, REPORT_MS)
}
setTimeout(() => process.exit(0), Number(secondsArg) * 1000)
