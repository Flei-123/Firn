'use strict'
// An operator that joins, runs one command and leaves. `node bot_say.cjs host port "<command>"`.
const { run } = require('../mob_kit.cjs')

run(async (bot) => {
  // the command's answer goes to stderr, for the gate's logs
  bot.client.on('system_chat', (d) => process.stderr.write(`${d.content}\n`))
  await bot.cmd(process.argv[4], 1500)
}, 60000)
