'use strict'
// The op bot "Helper" shared by the two steps of run_firn_trade.sh.
const path = require('path')
const root = process.env.MCBOT_MODULES || '/root/firn/tools/mcserver/node_modules'
const mc = require(path.join(root, 'minecraft-protocol'))

const VERSION = '1.20.1'
const COMMAND_MS = 400
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))

// Joins, hands `task(client, position, command)` the live connection and exits with its result.
function runHelper(host, port, limitMs, task) {
  const client = mc.createClient({ host, port: parseInt(port, 10), username: 'Helper', auth: 'offline', version: VERSION, hideErrors: true })
  const position = {}
  const command = async (text) => { client.chat('/' + text); await sleep(COMMAND_MS) }
  client.on('position', (packet) => Object.assign(position, { x: packet.x, y: packet.y, z: packet.z }))
  client.once('position', async () => {
    await sleep(1000)
    const ok = await task(client, position, command)
    client.end()
    process.exit(ok === false ? 1 : 0)
  })
  setTimeout(() => { console.error('helper timed out'); process.exit(1) }, limitMs)
}

module.exports = { runHelper, sleep, root, VERSION, COMMAND_MS }
