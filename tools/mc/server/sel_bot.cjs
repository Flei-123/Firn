// Two bots (OpBot, NoBot) on ONE server run the slots of sel_list.txt in order and record what each of them receives.
// Slots end on an answer, not on a timer: after a command both bots ask for a completion, and the server answers
// those in order, so everything the command sent has arrived before the next slot starts.
// usage: node sel_bot.cjs <host> <port> <sel_list.txt> <outdir>   -> <outdir>/sel_OpBot.json, sel_NoBot.json
const fs = require('fs')
const path = require('path')
const mc = require('/root/firn/tools/mcserver/node_modules/minecraft-protocol')
const [host, port, listPath, outDir] = process.argv.slice(2)
const flat = require('./lang_text.cjs').chatFlattener(process.env.CMD_LANG)
const FENCE_ID = 1000000
const GIVE_UP_MS = 900000
const PRESENCE = /^\S+ (joined|left) the game$/

const slots = fs.readFileSync(listPath, 'utf8').split('\n').filter((l) => l.length > 0).map((l) => {
  const [who, kind, ...rest] = l.split('|')
  return { who: who === 'Op' ? 'OpBot' : 'NoBot', kind, text: rest.join('|') }
})
let slot = -1

class Bot {
  constructor(name) {
    this.name = name
    this.events = slots.map((s) => ({ who: s.who, kind: s.kind, text: s.text, chat: [], pos: [], modes: [], tab: null }))
    this.presence = []
    this.fences = 0
    this.fenceDone = new Map()
    this.client = mc.createClient({ host, port: parseInt(port, 10), username: name, auth: 'offline', version: '1.20.1', hideErrors: true })
    this.spawned = new Promise((resolve) => this.client.once('position', resolve))
    this.listen()
  }

  now() { return this.events[slot] }

  listen() {
    const c = this.client
    c.on('system_chat', (p) => {
      const text = flat(p.content)
      if (PRESENCE.test(text)) this.presence.push(text)
      else if (this.now()) this.now().chat.push(text)
    })
    c.on('player_chat', (p) => { if (this.now()) this.now().chat.push('[' + flat(p.networkName) + '] ' + (p.plainMessage || '')) })
    c.on('position', (p) => {
      if (this.now()) this.now().pos.push([p.x, p.y, p.z, p.yaw, p.pitch, p.flags])
      c.write('teleport_confirm', { teleportId: p.teleportId })
    })
    c.on('game_state_change', (p) => { if (this.now() && p.reason === 3) this.now().modes.push(p.gameMode) })
    c.on('tab_complete', (p) => this.onTab(p))
    c.on('error', (e) => console.error(this.name, String(e.message).slice(0, 300)))
    c.on('end', (why) => console.error(this.name, 'connection ended', why))
  }

  onTab(p) {
    const fence = this.fenceDone.get(p.transactionId)
    if (fence) { this.fenceDone.delete(p.transactionId); fence(); return }
    const e = this.events[p.transactionId - 1]
    if (e) e.tab = { start: p.start, length: p.length, matches: p.matches.map((m) => m.match) }
  }

  fence() {
    const id = FENCE_ID + this.fences++
    return new Promise((resolve) => {
      this.fenceDone.set(id, resolve)
      this.client.write('tab_complete', { transactionId: id, text: '/' })
    })
  }

  act(i) {
    const s = slots[i]
    if (s.kind === 'cmd') this.client.chat('/' + s.text)
    else this.client.write('tab_complete', { transactionId: i + 1, text: s.text })
  }

  save() {
    fs.writeFileSync(path.join(outDir, `sel_${this.name}.json`), JSON.stringify({ name: this.name, events: this.events, presence: this.presence.sort() }))
  }
}

// The actor first: its fence proves the command ran. The other bot's fence then collects what the command sent to it.
async function runSlot(i, actor, other) {
  slot = i
  actor.act(i)
  await actor.fence()
  await other.fence()
  await actor.fence()
}

const left = (bot) => new Promise((resolve) => {
  const poll = setInterval(() => { if (bot.presence.some((t) => / left /.test(t))) { clearInterval(poll); resolve() } }, 50)
})

async function main() {
  const op = new Bot('OpBot')
  await op.spawned
  const no = new Bot('NoBot')
  await no.spawned
  await no.fence()
  await op.fence()
  for (let i = 0; i < slots.length; i++) await (slots[i].who === 'OpBot' ? runSlot(i, op, no) : runSlot(i, no, op))
  slot = -1
  op.save()
  op.client.end()
  await left(no)
  no.save()
  process.exit(0)
}
setTimeout(() => { console.error(`gave up in slot ${slot}`); process.exit(1) }, GIVE_UP_MS)
main()
