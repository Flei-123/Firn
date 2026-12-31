'use strict'
// The animals a generated world already has around the spawn point, before natural spawning can add any to speak of.
const { run } = require('./mob_kit.cjs')

const ANIMALS = ['pig', 'cow', 'sheep', 'chicken']
const RADIUS = 80

run(async (bot, facts) => {
  await bot.cmd('gamerule doMobSpawning false')
  const home = { ...bot.state.pos }
  await bot.ticks(200)
  const near = (e) => Math.abs(e.x - home.x) <= RADIUS && Math.abs(e.z - home.z) <= RADIUS
  facts.home = home
  facts.animals = ANIMALS.flatMap((s) => bot.of(s).filter((e) => !e.gone && near(e)).map((e) => ({ species: s, y: e.y, baby: !!e.baby })))
}, 3 * 60 * 1000)
