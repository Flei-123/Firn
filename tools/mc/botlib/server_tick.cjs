'use strict'
// One server tick, however slow the server is: a harmless "stop digging" is acknowledged by the next tick. update_time
// only arrives every 20 ticks, which is too coarse for timing redstone or fluids (see server_clock.cjs for seconds).
const CANCEL_DIGGING = 1
// A loaded server can take seconds per tick.
const SYNC_TIMEOUT_MS = 120000
// Several pings per 50 ms tick, so that no tick passes without one waiting.
const PING_INTERVAL_MS = 10

// wire: dig(sequence) sends the cancel of a dig nobody started; onAck(listener) reports acknowledged sequences.
// nextSequence(): a fresh block change sequence number. Returns tick(), which resolves after the next server tick.
// Only one call may be pending at a time.
function createTick(wire, { nextSequence, onTimeout }) {
  let pending = null
  wire.onAck((sequence) => { if (pending && sequence >= pending.sequence) pending.done() })
  return () => new Promise((resolve) => {
    const sequence = nextSequence()
    const done = () => { clearTimeout(timer); pending = null; resolve() }
    const timer = setTimeout(() => { onTimeout(); done() }, SYNC_TIMEOUT_MS)
    pending = { sequence, done }
    wire.dig(sequence)
  })
}

// Server ticks since the call, for timing what happens: cancels are streamed all the time and both servers send one
// acknowledgement per tick, after the tick's block changes. A bot that reads late still counts every tick, which a
// request per tick would not.
function createTickCounter(wire, { nextSequence }) {
  let count = 0
  let waiting = []
  wire.onAck(() => {
    count++
    for (const w of waiting.filter((x) => x.at <= count)) w.resolve()
    waiting = waiting.filter((x) => x.at > count)
  })
  const stream = setInterval(() => wire.dig(nextSequence()), PING_INTERVAL_MS)
  return {
    count: () => count,
    until: (at) => (count >= at ? Promise.resolve() : new Promise((resolve) => waiting.push({ at, resolve }))),
    stop: () => clearInterval(stream),
  }
}

// The wire of a minecraft-protocol 1.20.1 client; location(): the block to name in the cancel.
const tickWire = (client, location) => ({
  dig: (sequence) => client.write('block_dig', { status: CANCEL_DIGGING, location: location(), face: 1, sequence }),
  onAck: (listener) => client.on('acknowledge_player_digging', (d) => listener(d.sequenceId)),
})

module.exports = { createTick, createTickCounter, tickWire, CANCEL_DIGGING }
