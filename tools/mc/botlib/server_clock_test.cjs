'use strict'
const assert = require('assert')
const { ServerClock } = require('./server_clock.cjs')

async function main() {
  const clock = new ServerClock()
  let passed = false
  const wait = clock.seconds(2).then(() => { passed = true })
  clock.beat()
  clock.beat()
  await new Promise((r) => setImmediate(r))
  assert.strictEqual(passed, false, 'two beats are less than two full seconds')
  clock.beat()
  await wait
  assert.strictEqual(passed, true)
  assert.strictEqual(clock.waiting.length, 0)
  console.log('server_clock: ok')
}
main()
