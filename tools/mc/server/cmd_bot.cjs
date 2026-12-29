// Runs the commands of a list one by one and records what each of them sends back.
// usage: node cmd_bot.cjs <host> <port> <name> <cmd_list.txt> <out.json>
const fs = require('fs')
const mc = require('/root/firn/tools/mcserver/node_modules/minecraft-protocol')
const { createFence } = require('../botlib/fence.cjs')
const { ServerClock } = require('../botlib/server_clock.cjs')
const [host, port, name, listPath, outPath] = process.argv.slice(2)
const cmds = fs.readFileSync(listPath, 'utf8').split('\n').filter((l) => l.length > 0)
const GIVE_UP_MS = 900000
const events = cmds.map((cmd) => ({ cmd, chat: [], pos: [], modes: [], times: [] }))
let cur = -1
const slot = () => (cur >= 0 ? events[cur] : null)
const c = mc.createClient({ host, port: parseInt(port, 10), username: name, auth: 'offline', version: '1.20.1', hideErrors: true })
const fence = createFence(c)
const clock = new ServerClock()
const flat = require('./lang_text.cjs').chatFlattener(process.env.CMD_LANG)
let onChat = () => {}
const record = (line) => { const s = slot(); if (s) s.chat.push(line); onChat() }
c.on('system_chat', (p) => record(flat(p.content)))
c.on('player_chat', (p) => record('[' + flat(p.networkName) + '] ' + (p.plainMessage || '')))
c.on('position', (p) => { const s = slot(); if (s) s.pos.push([p.x, p.y, p.z, p.yaw, p.pitch, p.flags]); c.write('teleport_confirm', { teleportId: p.teleportId }) })
c.on('game_state_change', (p) => { const s = slot(); if (s && p.reason === 3) s.modes.push(p.gameMode) })
c.on('update_time', (p) => { const s = slot(); if (s) s.times.push(Number(p.time)); clock.beat() })
c.on('error', (e) => console.error(String(e.message).slice(0, 300)))
async function run() {
  await fence()
  for (cur = 0; cur < cmds.length; cur++) {
    // vanilla broadcasts a message argument through its asynchronous chat chain: the fence can overtake it
    const spoken = /^say \S/.test(cmds[cur]) ? new Promise((resolve) => { onChat = resolve }) : null
    c.chat('/' + cmds[cur])
    await fence()
    await spoken
    // vanilla does not sync the time when it is set, only with its next regular update_time
    if (/^time (set|add)/.test(cmds[cur])) await clock.seconds(0)
  }
  fs.writeFileSync(outPath, JSON.stringify({ name, events }))
  process.exit(0)
}
c.on('end', (why) => { console.error(`connection ended at command ${cur}: ${why}`); process.exit(1) })
c.once('position', () => run().catch((e) => { console.error(e.message); process.exit(1) }))
setTimeout(() => { console.error(`gave up at command ${cur}`); process.exit(1) }, GIVE_UP_MS)
