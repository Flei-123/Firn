// SPDX-License-Identifier: MPL-2.0
// usage: village_dump.cjs <client.json> <probe dump> -- the probe dump with its block columns replaced by what a client got from
// the server (village_bot.cjs), so WgStructureBlockOracle judges the delivered chunks. Loot and entity lines stay.
'use strict'
const fs = require('fs')
const { stateName } = require('../server/box_wire763.cjs')

const HEIGHT = 384

const [clientPath, probePath] = process.argv.slice(2)
const client = JSON.parse(fs.readFileSync(clientPath, 'utf8'))

function column(states, lx, lz) {
  const runs = []
  for (let y = HEIGHT - 1; y >= 0; y--) {
    const name = stateName(states[(y << 8) | (lz << 4) | lx])
    const last = runs[runs.length - 1]
    if (last && last.name === name) last.n++
    else runs.push({ name, n: 1 })
  }
  return `${lx} ${lz} ${runs.map((r) => `${r.name}*${r.n}`).join(' ')}`
}

function chunk(cx, cz) {
  const got = client.chunks[`${cx},${cz}`]
  if (!got) throw new Error(`the client has no chunk ${cx},${cz}`)
  const bytes = Buffer.from(got.states, 'base64')
  const states = new Uint16Array(bytes.buffer, bytes.byteOffset, bytes.length / 2)
  const out = []
  for (let lx = 0; lx < 16; lx++) for (let lz = 0; lz < 16; lz++) out.push(column(states, lx, lz))
  return out
}

const out = []
for (const line of fs.readFileSync(probePath, 'utf8').split('\n')) {
  if (/^\d/.test(line)) continue
  out.push(line)
  const header = line.split(' ')
  if (header[0] === 'chunk') out.push(...chunk(Number(header[2]), Number(header[3])))
}
process.stdout.write(out.join('\n'))
