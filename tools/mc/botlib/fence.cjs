'use strict'
// "Everything my last packet caused has arrived": both servers handle chat commands and completion requests of a
// connection in order, so the answer to a completion request sent after a command closes that command's output.
// A fixed wall-clock sleep cannot promise that on a loaded machine.
const FIRST_FENCE_ID = 1000000

// client: a minecraft-protocol client. Returns fence(), a promise for the next answered completion request.
function createFence(client) {
  const pending = new Map()
  let nextId = FIRST_FENCE_ID
  client.on('tab_complete', (p) => {
    const resolve = pending.get(p.transactionId)
    if (!resolve) return
    pending.delete(p.transactionId)
    resolve()
  })
  return () => new Promise((resolve) => {
    const id = nextId++
    pending.set(id, resolve)
    client.write('tab_complete', { transactionId: id, text: '/' })
  })
}

module.exports = { createFence, FIRST_FENCE_ID }
