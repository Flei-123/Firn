'use strict'
// The animals a generated world already has around the origin; the gate switched natural spawning off before the join.
const { run } = require('./mob_kit.cjs')

const ANIMALS = ['pig', 'cow', 'sheep', 'chicken']

run(async (bot, facts) => {
  const home = { ...bot.state.pos }
  await bot.ticks(200)
  facts.home = home
  facts.animals = ANIMALS.flatMap((s) => bot.of(s).filter((e) => !e.gone).map((e) => ({ species: s, x: e.bornX, y: e.y, z: e.bornZ, baby: !!e.baby })))
}, 3 * 60 * 1000)
