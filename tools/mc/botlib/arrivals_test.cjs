'use strict'
const assert = require('assert')
const { ServerClock } = require('./server_clock.cjs')
const { Arrivals } = require('./arrivals.cjs')

const settle = () => new Promise((resolve) => setImmediate(resolve))

async function main() {
  const clock = new ServerClock()
  const arrivals = new Arrivals(clock)
  const second = async () => { clock.beat(); clock.beat(); await settle() }
  let done = false
  const wait = arrivals.after(() => {}).then(() => { done = true })
  arrivals.position()
  await second()
  arrivals.respawn()
  await second()
  assert.strictEqual(done, false, 'a position without respawn and a respawn without position are no arrival')
  arrivals.position()
  await second()
  await second()
  await wait
  assert.strictEqual(done, true)
  console.log('  ok    botlib/arrivals')
}
main()
