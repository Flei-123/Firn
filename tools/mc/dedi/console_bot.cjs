'use strict'
// Joins and prints every command message it is shown, until it is kicked. usage: console_bot.cjs <host> <port>
const path = require('path')
const root = process.env.MCBOT_MODULES || '/root/firn/tools/mcserver/node_modules'
const mc = require(path.join(root, 'minecraft-protocol'))
const ChatMessage = require(path.join(root, 'prismarine-chat'))('1.20.1')

const [host, port] = process.argv.slice(2)
const client = mc.createClient({ host, port: Number(port), username: 'ConBot', auth: 'offline', version: '1.20.1' })

function done (code) {
  client.end()
  process.exit(code)
}

client.on('position', (d) => client.write('teleport_confirm', { teleportId: d.teleportId }))
client.on('login', () => console.error('joined'))
client.on('system_chat', (d) => {
  const json = JSON.parse(d.content)
  // Join and leave notices are yellow; they are no command output.
  if (json.color === 'yellow') return
  const style = [json.color, json.italic ? 'italic' : ''].filter(Boolean).join(' ')
  console.log(new ChatMessage(json).toString() + (style ? ` (${style})` : ''))
})
// Vanilla sends /say as a chat message of its own kind, Firn as a system message; a player reads the same line.
client.on('profileless_chat', (d) => {
  console.log(`[${new ChatMessage(JSON.parse(d.name))}] ${new ChatMessage(JSON.parse(d.message))}`)
})
client.on('kick_disconnect', () => done(0))
client.on('end', () => done(0))
setTimeout(() => done(2), 120000)
