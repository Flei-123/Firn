'use strict'
// Mount inventories across a restart: `write` fills a donkey and a llama in pens, `read` reports what they still hold.
// `node bot_mobpack_persist.cjs host port write|read` (through mob_persist_run.sh).
const { run } = require('./mob_kit.cjs')
const ride = require('./ride_kit.cjs')
const windows = require('./window_kit.cjs')

const phase = process.argv[4]
const Y = 150
const PEN_RADIUS = 2
const PENS = { donkey: 0, llama: 10 }
const KEY_SWAG = 20

async function pen(bot, x) {
  const [lo, hi] = [x - PEN_RADIUS, x + PEN_RADIUS]
  await bot.cmd(`fill ${lo} ${Y - 1} ${-PEN_RADIUS} ${hi} ${Y - 1} ${PEN_RADIUS} minecraft:stone`, 300)
  await bot.cmd(`fill ${lo} ${Y} ${-PEN_RADIUS} ${hi} ${Y + 1} ${PEN_RADIUS} minecraft:stone hollow`, 300)
  await bot.cmd(`fill ${lo + 1} ${Y} ${-PEN_RADIUS + 1} ${hi - 1} ${Y + 1} ${PEN_RADIUS - 1} minecraft:air`, 300)
}

async function beside(bot, mob) {
  await bot.cmd(`tp MobBot ${(mob.x - 1.5).toFixed(1)} ${Y}.0 ${mob.z.toFixed(1)}`, 500)
  await bot.stand(mob.x - 1.5, Y, mob.z, -90)
}

async function pick(bot, got, species) {
  await bot.cmd(`tp MobBot ${PENS[species]}.5 ${Y}.0 0.5`, 600)
  await bot.stand(PENS[species] + 0.5, Y, 0.5)
  const mob = await bot.summon(species, PENS[species] + 0.5, Y, 0.5)
  await bot.ticks(10)
  if (!(await ride.tame(bot, got, mob))) throw new Error(`${species} not tamed`)
  if (ride.mounted(bot, got, mob)) await ride.getOff(bot, got, mob)
  return mob
}

async function load(bot, got, win, species, items) {
  const mob = await pick(bot, got, species)
  await beside(bot, mob)
  await ride.use(bot, mob, 'chest')
  if (!(await windows.openByClick(bot, win, mob))) throw new Error(`no window on the ${species}`)
  for (const slot of await windows.stock(bot, win, items)) await windows.shift(bot, win, slot)
  const held = windows.own(bot, win)
  await windows.close(bot, win)
  return held
}

async function build(bot, got, win, facts) {
  await bot.cmd('gamerule doMobSpawning false')
  await bot.cmd('gamerule doDaylightCycle false')
  await bot.cmd('time set midnight')
  await bot.cmd('kill @e[type=!player]', 800)
  for (const x of Object.values(PENS)) await pen(bot, x)
  facts.donkey = { held: await load(bot, got, win, 'donkey', [{ name: 'saddle' }, { name: 'stone', count: 7 }, { name: 'diamond_sword', nbt: windows.named('Keepsake') }]) }
  facts.llama = { held: await load(bot, got, win, 'llama', [{ name: 'blue_carpet' }, { name: 'dirt', count: 3 }]) }
}

async function read(bot, got, win, facts) {
  for (const species of Object.keys(PENS)) {
    await bot.cmd(`tp MobBot ${PENS[species]}.5 ${Y + 3}.0 0.5`, 1500)
    const mob = await bot.until(() => bot.of(species)[0], 200)
    if (!mob) throw new Error(`the ${species} is gone`)
    await beside(bot, mob)
    const open = await windows.openByClick(bot, win, mob)
    // The llama's chest size is rolled, so only its first slots are the same on both servers.
    const held = windows.own(bot, win)
    facts[species] = { open, held: species === 'llama' ? held.split(',').slice(0, 3).join(',') : held }
    if (species === 'llama') facts[species].swag = got.meta.get(`${mob.id}:${KEY_SWAG}`)
    await windows.close(bot, win)
  }
}

run(async (bot, facts) => {
  const got = ride.listen(bot)
  const win = windows.watchWindows(bot)
  await (phase === 'write' ? build : read)(bot, got, win, facts)
}, 600000)
