const fs = require('fs')
const { connect, varint, readVarint, str, i64, Cur, readAnonNbt } = require('./wire777.cjs')
const { createVitals } = require('./bot777_vitals.cjs')

const [host, portArg, name, scriptPath, outPath, langPath] = process.argv.slice(2)
const port = parseInt(portArg, 10)
const { FIRST_FENCE_ID } = require('../botlib/fence.cjs')
let awaitedTxn = -1
const ID = {
  keepAliveIn: 45, keepAliveOut: 28, positionIn: 73, teleportConfirm: 0, commands: 16, systemChat: 124, suggestions: 15,
  blockEntity: 6, chunk: 46, tickEnd: 13, chatCommand: 7, chatCommandSigned: 8, suggestOut: 15, disconnect: 0x1d,
}
const lang = langPath && fs.existsSync(langPath) ? JSON.parse(fs.readFileSync(langPath, 'utf8')) : {}

function render(v) {
  if (v === null || v === undefined) return ''
  if (typeof v === 'string' || typeof v === 'number' || typeof v === 'bigint') return String(v)
  if (Array.isArray(v)) return v.map(render).join('')
  let s = ''
  if (v.text !== undefined) s += String(v.text)
  if (v.translate !== undefined) {
    const args = (v.with || []).map(render)
    const tpl = lang[v.translate]
    if (tpl) {
      let i = 0
      s += tpl.replace(/%(\d+\$)?s/g, (m, n) => (n ? args[parseInt(n, 10) - 1] : args[i++]) ?? '')
    } else {
      s += v.translate + (args.length ? '[' + args.join('|') + ']' : '')
    }
  }
  if (v.extra) s += render(v.extra)
  return s
}

const result = { declare: null, cmds: [], tabs: [], blockEntities: [], chunkBlockEntities: [] }
const lines = fs.readFileSync(scriptPath, 'utf8').split('\n').filter((l) => l.length > 0)
let current = null
let joinedAt = 0
let done = false
let tickTimer = null

function finish() {
  if (done) return
  done = true
  if (tickTimer) clearInterval(tickTimer)
  fs.writeFileSync(outPath, JSON.stringify(result))
  link.close()
  process.exit(0)
}

function sendCommand(text) {
  const signed = /^(say|msg|tell|w|me|teammsg|tm)\b/.test(text)
  if (!signed) return send(ID.chatCommand, str(text))
  send(ID.chatCommandSigned, Buffer.concat([str(text), i64(Date.now()), i64(0), varint(0), varint(0), Buffer.alloc(3), Buffer.from([0])]))
}

const vitals = createVitals({ send, varint, readVarint, result })

function nextLine(i) {
  if (i >= lines.length) return finish()
  const line = lines[i]
  const pause = vitals.directive(line)
  if (pause !== null) return setTimeout(() => nextLine(i + 1), pause)
  if (line.startsWith('?')) {
    const text = line.slice(1)
    current = { tab: text, txn: i + 1 }
    // vanilla drops a pending completion request when a newer one arrives: wait for this answer itself
    awaitedTxn = i + 1
    send(ID.suggestOut, Buffer.concat([varint(awaitedTxn), str(text)]))
  } else {
    current = { line, out: [] }
    result.cmds.push(current)
    sendCommand(line)
    // same rule as botlib/fence.cjs: the answer to this request closes the output of the command
    awaitedTxn = FIRST_FENCE_ID + i
    send(ID.suggestOut, Buffer.concat([varint(awaitedTxn), str('/')]))
  }
}

function onPlay(id, body) {
  vitals.record(id, body)
  if (id === ID.keepAliveIn) send(ID.keepAliveOut, body.subarray(0, 8))
  else if (id === ID.positionIn) {
    if (process.env.BOT_DEBUG) console.error('pos', body.toString('hex'))
    const r = readVarint(body, 0)
    const f = Buffer.alloc(32)
    body.copy(f, 0, r[1], r[1] + 24)
    body.copy(f, 24, r[1] + 48, r[1] + 56)
    send(ID.teleportConfirm, Buffer.concat([varint(r[0]), f]))
    if (!joinedAt) {
      joinedAt = Date.now()
      tickTimer = setInterval(() => send(ID.tickEnd, Buffer.alloc(0)), 50)
      setTimeout(() => nextLine(0), 2500)
    }
  } else if (id === ID.commands) result.declare = body.toString('hex')
  else if (id === ID.systemChat) {
    try {
      const c = new Cur(body)
      const raw = readAnonNbt(c)
      if (process.env.BOT_RAW) console.error(JSON.stringify(raw, (k, v) => typeof v === 'bigint' ? Number(v) : v))
      const msg = render(raw)
      if (current && current.out) current.out.push(msg)
    } catch (e) {
      if (current && current.out) current.out.push('<undecodable ' + e.message + '>')
    }
  } else if (id === ID.suggestions) {
    const c = new Cur(body)
    const txn = c.varint()
    const start = c.varint()
    const length = c.varint()
    const n = c.varint()
    const matches = []
    for (let i = 0; i < n; i++) {
      matches.push(c.string())
      if (c.u8()) readAnonNbt(c)
    }
    if (txn < FIRST_FENCE_ID) result.tabs.push({ txn, start, length, matches })
    if (txn === awaitedTxn) nextLine(txn < FIRST_FENCE_ID ? txn : txn - FIRST_FENCE_ID + 1)
  } else if (id === ID.blockEntity) {
    const c = new Cur(body)
    const v = c.i64()
    const type = c.varint()
    const nbt = body.subarray(c.at).toString('hex')
    result.blockEntities.push({ pos: v.toString(), type, nbt })
  } else if (id === ID.disconnect) {
    result.disconnect = body.toString('hex')
  }
}

const link = connect({ host, port, name, onPlay, onClose: finish })
const send = link.send
setTimeout(finish, 120000)
