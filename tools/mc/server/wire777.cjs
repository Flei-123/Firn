// SPDX-License-Identifier: MPL-2.0
// Protocol 777 transport shared by the 26.3 gate bots: framing, login, configuration and the field readers they need.
'use strict'
const net = require('net')
const zlib = require('zlib')
const crypto = require('crypto')

const PROTOCOL = 777
const LOGIN = { disconnect: 0, success: 2, compression: 3 }
const LOGIN_ACKNOWLEDGED = 3
const CONFIG = { disconnect: 2, finishIn: 3, finishOut: 3, keepAliveIn: 4, keepAliveOut: 4, knownOut: 7, knownIn: 15 }

function varint(n) {
  const b = []
  let v = n >>> 0
  do {
    let x = v & 127
    v >>>= 7
    if (v) x |= 128
    b.push(x)
  } while (v)
  return Buffer.from(b)
}

function readVarint(buf, at) {
  let r = 0
  let shift = 0
  for (;;) {
    if (at >= buf.length) return null
    const b = buf[at++]
    r |= (b & 127) << shift
    if (!(b & 128)) return [r >>> 0, at]
    shift += 7
  }
}

function str(s) {
  const b = Buffer.from(s, 'utf8')
  return Buffer.concat([varint(b.length), b])
}

function i16(n) {
  const b = Buffer.alloc(2)
  b.writeInt16BE(n)
  return b
}

function i64(n) {
  const b = Buffer.alloc(8)
  b.writeBigInt64BE(BigInt(n))
  return b
}

class Cur {
  constructor(buf, at = 0) { this.buf = buf; this.at = at }
  u8() { return this.buf[this.at++] }
  i16() { const v = this.buf.readInt16BE(this.at); this.at += 2; return v }
  i32() { const v = this.buf.readInt32BE(this.at); this.at += 4; return v }
  i64() { const v = this.buf.readBigInt64BE(this.at); this.at += 8; return v }
  f32() { const v = this.buf.readFloatBE(this.at); this.at += 4; return v }
  f64() { const v = this.buf.readDoubleBE(this.at); this.at += 8; return v }
  varint() { const r = readVarint(this.buf, this.at); this.at = r[1]; return r[0] }
  string() { const n = this.varint(); const s = this.buf.toString('utf8', this.at, this.at + n); this.at += n; return s }
  nstring() { const n = this.i16() & 0xffff; const s = this.buf.toString('utf8', this.at, this.at + n); this.at += n; return s }
}

function readPayload(c, tag) {
  switch (tag) {
    case 1: return c.u8()
    case 2: return c.i16()
    case 3: return c.i32()
    case 4: return c.i64()
    case 5: return c.f32()
    case 6: return c.f64()
    case 7: { const n = c.i32(); c.at += n; return '[bytes]' }
    case 8: return c.nstring()
    case 9: {
      const t = c.u8()
      const n = c.i32()
      const a = []
      for (let i = 0; i < n; i++) a.push(readPayload(c, t))
      return a
    }
    case 10: {
      const o = {}
      for (;;) {
        const t = c.u8()
        if (t === 0) break
        const k = c.nstring()
        o[k] = readPayload(c, t)
      }
      return o
    }
    case 11: { const n = c.i32(); c.at += 4 * n; return '[ints]' }
    case 12: { const n = c.i32(); c.at += 8 * n; return '[longs]' }
  }
  throw new Error('bad nbt tag ' + tag)
}

function readAnonNbt(c) {
  const t = c.u8()
  if (t === 0) return null
  return readPayload(c, t)
}

function offlineUuid(n) {
  if (process.env.BOT_UUID) return Buffer.from(process.env.BOT_UUID.replace(/-/g, ''), 'hex')
  const h = crypto.createHash('md5').update('OfflinePlayer:' + n).digest()
  h[6] = (h[6] & 0x0f) | 0x30
  h[8] = (h[8] & 0x3f) | 0x80
  return h
}

// Splits the stream into packets; `threshold` changes when login turns compression on.
function makeFramer() {
  let threshold = -1
  let acc = Buffer.alloc(0)
  return {
    compress(t) { threshold = t },
    encode(payload) {
      if (threshold < 0) return Buffer.concat([varint(payload.length), payload])
      if (payload.length < threshold) return Buffer.concat([varint(payload.length + 1), Buffer.from([0]), payload])
      const z = zlib.deflateSync(payload)
      const head = varint(payload.length)
      return Buffer.concat([varint(head.length + z.length), head, z])
    },
    decode(chunk, onPacket) {
      acc = Buffer.concat([acc, chunk])
      for (;;) {
        const len = readVarint(acc, 0)
        if (!len || acc.length < len[1] + len[0]) return
        let payload = acc.subarray(len[1], len[1] + len[0])
        acc = acc.subarray(len[1] + len[0])
        if (threshold >= 0) {
          const u = readVarint(payload, 0)
          payload = u[0] === 0 ? payload.subarray(u[1]) : zlib.inflateSync(payload.subarray(u[1]))
        }
        const id = readVarint(payload, 0)
        onPacket(id[0], payload.subarray(id[1]))
      }
    },
  }
}

// `echoPacks` claims the server's data packs, so registry entries arrive as bare names.
function connect({ host, port, name, onPlay, onConfig, onClose, echoPacks }) {
  const framer = makeFramer()
  const sock = net.connect(port, host)
  let state = 'login'
  const send = (id, body) => sock.write(framer.encode(Buffer.concat([varint(id), body])))

  function login(id, body) {
    if (id === LOGIN.compression) framer.compress(readVarint(body, 0)[0])
    else if (id === LOGIN.success) { send(LOGIN_ACKNOWLEDGED, Buffer.alloc(0)); state = 'config' }
    else if (id === LOGIN.disconnect) { console.error('login disconnect', body.toString('utf8')); process.exit(2) }
  }

  function configure(id, body) {
    if (id === CONFIG.knownIn) send(CONFIG.knownOut, echoPacks ? body : varint(0))
    else if (id === CONFIG.keepAliveIn) send(CONFIG.keepAliveOut, body)
    else if (id === CONFIG.finishIn) { send(CONFIG.finishOut, Buffer.alloc(0)); state = 'play' }
    else if (id === CONFIG.disconnect) { console.error('config disconnect'); process.exit(2) }
    else if (onConfig) onConfig(id, body)
  }

  const handlers = { login, config: configure, play: onPlay }
  sock.on('connect', () => {
    send(0, Buffer.concat([varint(PROTOCOL), str(host), Buffer.from([port >> 8, port & 255]), varint(2)]))
    send(0, Buffer.concat([str(name), offlineUuid(name)]))
  })
  // One undecodable packet must not end the run: the bot reports it and keeps reading.
  const dispatch = (id, body) => { try { handlers[state](id, body) } catch (e) { console.error('packet error', id, e.message) } }
  sock.on('data', (chunk) => framer.decode(chunk, dispatch))
  sock.on('error', (e) => { console.error('socket error', e.message); if (onClose) onClose() })
  if (onClose) sock.on('close', onClose)
  return { send, close: () => sock.destroy() }
}

module.exports = { connect, varint, readVarint, str, i16, i64, Cur, readAnonNbt }
