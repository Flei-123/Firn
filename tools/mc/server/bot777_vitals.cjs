'use strict'
// Body half of bot777: script lines starting with "!" act as the player does, and what the server says about health and death is
// recorded in the section format check_vitals.cjs compares.
const ID = { damageIn: 25, deathIn: 69, respawnIn: 84, healthIn: 106, clientCommand: 12, heldSlot: 54, creativeSlot: 57, useItem: 67, playerLoaded: 44 }

function createVitals({ send, varint, readVarint, result }) {
  let sequence = 0
  let section = null
  result.sections = []
  result.errors = []
  result.kicked = null

  const rec = (k, v) => { if (section) section.events.push({ k, ...v }) }

  const actions = {
    mark(name) {
      section = { name, events: [] }
      result.sections.push(section)
    },
    // A single item without components.
    give(slot, item) {
      const head = Buffer.alloc(2)
      head.writeInt16BE(Number(slot))
      send(ID.creativeSlot, Buffer.concat([head, varint(1), varint(Number(item)), varint(0), varint(0)]))
    },
    held(slot) { const b = Buffer.alloc(2); b.writeInt16BE(Number(slot)); send(ID.heldSlot, b) },
    use() { send(ID.useItem, Buffer.concat([varint(0), varint(++sequence), Buffer.alloc(8)])) },
    respawn() { send(ID.clientCommand, varint(0)) },
    // Item use is ignored until the client says it has loaded.
    loaded() { send(ID.playerLoaded, Buffer.alloc(0)) },
    wait() {},
  }

  // Runs a "!" line and returns how long to wait before the next one, or null for an ordinary command.
  function directive(line) {
    if (!line.startsWith('!')) return null
    const [name, ...args] = line.slice(1).split(' ')
    if (name === 'wait') return Number(args[0])
    if (!actions[name]) result.errors.push('unknown directive ' + name)
    else actions[name](...(name === 'mark' ? [args.join(' ')] : args))
    return 450
  }

  function record(id, body) {
    if (id === ID.healthIn) {
      const food = readVarint(body, 4)
      rec('health', { health: body.readFloatBE(0), food: food[0], saturation: body.readFloatBE(food[1]) })
    } else if (id === ID.damageIn) {
      const entity = readVarint(body, 0)
      rec('damage', { type: readVarint(body, entity[1])[0] })
    } else if (id === ID.deathIn) rec('death', {})
    else if (id === ID.respawnIn) rec('respawn', {})
  }

  return { directive, record }
}

module.exports = { createVitals }
