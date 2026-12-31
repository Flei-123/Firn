// SPDX-License-Identifier: MPL-2.0
// Reads the paletted containers of a 1.20.1 chunk packet.
'use strict'

function varint(buf, o) {
  let r = 0, s = 0, b
  do { b = buf[o.p++]; r |= (b & 127) << s; s += 7 } while (b & 128)
  return r
}

function container(buf, o, maxIndirect) {
  const bits = buf[o.p++]
  let pal = null, single = 0
  if (bits === 0) single = varint(buf, o)
  else if (bits <= maxIndirect) {
    const n = varint(buf, o)
    pal = []
    for (let i = 0; i < n; i++) pal.push(varint(buf, o))
  }
  const n = varint(buf, o)
  const longs = []
  for (let i = 0; i < n; i++) { longs.push(buf.readBigUInt64BE(o.p)); o.p += 8 }
  return { bits, pal, single, longs }
}

function entry(c, idx) {
  if (c.bits === 0) return c.single
  const per = Math.floor(64 / c.bits)
  const l = c.longs[Math.floor(idx / per)]
  const v = Number((l >> BigInt((idx % per) * c.bits)) & ((1n << BigInt(c.bits)) - 1n))
  return c.pal ? c.pal[v] : v
}

module.exports = { container, entry }
