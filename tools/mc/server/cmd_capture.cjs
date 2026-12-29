// Records the declare_commands frames a join produces. usage: node cmd_capture.cjs <host> <port> <name> <out.json>
const fs = require('fs')
const mc = require('/root/firn/tools/mcserver/node_modules/minecraft-protocol')
const { createFence } = require('../botlib/fence.cjs')
const [host, port, name, outPath] = process.argv.slice(2)
const DECLARE_COMMANDS_ID = 0x10
const GIVE_UP_MS = 300000
const frames = []
const c = mc.createClient({ host, port: parseInt(port, 10), username: name, auth: 'offline', version: '1.20.1', hideErrors: true })
const fence = createFence(c)
const hook = () => {
  const d = c.deserializer
  if (d.__hooked) return
  d.__hooked = true
  const origTransform = d._transform.bind(d)
  d._transform = (chunk, enc, cb) => {
    if (chunk.length > 0 && chunk[0] === DECLARE_COMMANDS_ID) frames.push(chunk.toString('hex'))
    return origTransform(chunk, enc, cb)
  }
}
c.on('state', hook)
hook()
c.on('error', (e) => console.error('err', e.message.slice(0, 80)))
let joined = false
c.on('end', (why) => { console.error(`${name}: connection ended (joined: ${joined}): ${why}`); process.exit(1) })
// The first position ends the join sequence; the fence collects what was still on its way.
c.once('position', async (p) => {
  joined = true
  c.write('teleport_confirm', { teleportId: p.teleportId })
  await fence()
  fs.writeFileSync(outPath, JSON.stringify(frames))
  process.exit(0)
})
setTimeout(() => { console.error(`${name}: no answer within ${GIVE_UP_MS} ms (joined: ${joined})`); process.exit(1) }, GIVE_UP_MS)
