'use strict'
// World state around the player: weather, a frozen sun, sleeping through the night, getting up early and a lightning strike.
const { run, NAME } = require('./vitals_bot.cjs')

const LEAVE_BED = 2
// Long enough for a level to fade fully in or out.
const FADE_TICKS = 120
// A bolt burns out and a sleeper is woken within these.
const BOLT_TICKS = 200
const NIGHT_SKIP_TICKS = 160

async function weather(b) {
  for (const kind of ['rain', 'thunder', 'clear']) {
    await b.mark(`weather ${kind}`)
    await b.cmd(`weather ${kind}`, 0)
    await b.ticks(FADE_TICKS)
  }
}

async function clock(b) {
  await b.mark('sun frozen')
  await b.cmd('gamerule doDaylightCycle false', 2500)
  b.clock()
  await b.mark('sun running')
  await b.cmd('gamerule doDaylightCycle true', 2500)
  b.clock()
}

async function placeBed(b) {
  b.rebase()
  await b.cmd(`setblock ${b.at(2, 0, 0)} red_bed[part=foot,facing=east]`, 100)
  await b.cmd(`setblock ${b.at(3, 0, 0)} red_bed[part=head,facing=east]`, 600)
}

async function sleeping(b) {
  await placeBed(b)
  await b.cmd('time set 13000', 1500)
  b.watch('watchPose', true)
  await b.mark('lie down and get up')
  await b.place(2, 0, 0, 1)
  await b.sleep(1500)
  await b.action(LEAVE_BED)
  await b.sleep(1500)
  await b.mark('sleep through')
  await b.place(2, 0, 0, 1)
  await b.ticks(NIGHT_SKIP_TICKS)
  b.clock()
  b.watch('watchPose', false)
  await b.cmd(`setblock ${b.at(2, 0, 0)} air`, 50)
  await b.cmd(`setblock ${b.at(3, 0, 0)} air`, 200)
  await b.reset()
}

async function lightning(b) {
  await b.mark('lightning')
  await b.cmd('summon lightning_bolt ~ ~ ~', 0)
  await b.ticks(BOLT_TICKS)
}

run(async (b) => {
  b.watch('settle', true)
  for (const rule of ['spawnRadius 0', 'doWeatherCycle false', 'naturalRegeneration false', 'doFireTick false']) await b.cmd(`gamerule ${rule}`)
  await b.cmd('weather clear')
  await b.cmd('time set 1000')
  await b.reset()
  await weather(b)
  await clock(b)
  await sleeping(b)
  await lightning(b)
}, 200000)
