'use strict'
const { EventEmitter } = require('events')
const { createFence, FIRST_FENCE_ID } = require('./fence.cjs')

const client = new EventEmitter()
const sent = []
client.write = (name, data) => sent.push({ name, data })
const fence = createFence(client)
const done = []
fence().then(() => done.push('first'))
fence().then(() => done.push('second'))

const answer = (transactionId) => client.emit('tab_complete', { transactionId })
const check = (ok, what) => { if (!ok) { console.log(`  FAIL  botlib/fence: ${what}`); process.exit(1) } }

async function main() {
  check(sent.length === 2 && sent[0].name === 'tab_complete' && sent[1].data.transactionId === FIRST_FENCE_ID + 1, 'one request per fence, ids counted up')
  answer(1)
  answer(FIRST_FENCE_ID + 1)
  await new Promise((resolve) => setImmediate(resolve))
  check(done.join() === 'second', 'a fence resolves only on the answer to its own request')
  answer(FIRST_FENCE_ID)
  await new Promise((resolve) => setImmediate(resolve))
  check(done.join() === 'second,first', 'the older fence resolves on its own answer')
  console.log('  ok    botlib/fence')
}
main()
