// SPDX-License-Identifier: MPL-2.0
// Reading border_bot dumps and naming their block states.
'use strict'
const fs = require('fs')
const path = require('path')
const root = process.env.MCBOT_MODULES || '/root/firn/tools/mcserver/node_modules'
const mcData = require(path.join(root, 'minecraft-data'))('1.20.1')

const BLOCKS = 24 * 4096
const RECORD = 8 + BLOCKS * 2

function load(file) {
  const raw = fs.readFileSync(file)
  const out = new Map()
  for (let p = 0; p < raw.length; p += RECORD) {
    const blocks = new Uint16Array(raw.buffer.slice(raw.byteOffset + p + 8, raw.byteOffset + p + RECORD))
    out.set(`${raw.readInt32LE(p)},${raw.readInt32LE(p + 4)}`, blocks)
  }
  return out
}

function describe(id) {
  const block = mcData.blocksByStateId[id]
  let rest = id - block.minStateId
  const props = []
  for (const s of [...(block.states || [])].reverse()) {
    const v = rest % s.num_values
    rest = Math.floor(rest / s.num_values)
    const value = s.type === 'bool' ? v === 0 : s.values ? s.values[v] : v
    props.unshift(`${s.name}=${value}`)
  }
  return props.length ? `${block.name}[${props.join(',')}]` : block.name
}

module.exports = { BLOCKS, load, describe }
