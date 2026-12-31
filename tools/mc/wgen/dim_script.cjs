'use strict'
// The command script of the dimension bots. Everything waits on the server: a fixed wall-clock schedule ends the
// run before a loaded server has moved the player.
const SETTLE_S = 3
const MIN_CHUNKS = 9
const CHUNK_LIMIT_S = 120

const DEFAULT_COMMANDS = [
  'tp 9 52 9',
  'execute in minecraft:the_nether run tp 8 70 8',
  'execute in minecraft:overworld run tp 0 120 0',
  'execute in minecraft:the_end run tp 100 50 0',
  'execute in minecraft:the_nether run tp 8 70 8',
]

function commands() {
  return process.env.DIM_CMDS ? JSON.parse(process.env.DIM_CMDS) : DEFAULT_COMMANDS
}

// dimension(): where the player is now. chunks(): chunks received there.
async function runDimScript({ clock, arrivals, send, dimension, chunks }) {
  await clock.seconds(SETTLE_S)
  for (const command of commands()) {
    const target = /^execute in (\S+)/.exec(command)
    if (target && target[1] !== dimension()) await arrivals.after(() => send(command))
    else send(command)
    await clock.seconds(SETTLE_S)
  }
  for (let s = 0; s < CHUNK_LIMIT_S && chunks() < MIN_CHUNKS; s++) await clock.seconds(1)
}

module.exports = { runDimScript }
