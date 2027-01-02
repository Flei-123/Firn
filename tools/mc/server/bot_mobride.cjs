'use strict'
// Riding: saddles, taming, steering and getting off. `node bot_mobride.cjs host port [scenario]`.
const { run } = require('./mob_kit.cjs')
const { reset } = require('./mob_watch.cjs')

const { listen, summonAdult, mounted, use, mount, getOff, ride, tame } = require('./ride_kit.cjs')

const FLAG_SADDLED = 4

const saddleBit = (got, e) => (got.meta.get(`${e.id}:17`) & FLAG_SADDLED) !== 0

function baited(species, bait, key) {
  return async (bot, got) => {
    const e = await summonAdult(bot, species)
    const bare = await mount(bot, got, e)
    await use(bot, e, 'saddle')
    const saddled = got.meta.get(`${e.id}:${key}`) === true
    const seated = await mount(bot, got, e)
    await bot.hold(bait)
    return { mountsBare: bare, saddled, seated, ...(await ride(bot, got, e)) }
  }
}

function steed(species) {
  return async (bot, got) => {
    const e = await summonAdult(bot, species)
    // an untamed one may have thrown the rider before anyone looks
    await mount(bot, got, e)
    const first = got.carriedMe.has(e.id)
    const tamed = await tame(bot, got, e)
    if (mounted(bot, got, e)) await getOff(bot, got, e)
    await use(bot, e, 'saddle')
    const saddled = saddleBit(got, e)
    const seated = await mount(bot, got, e)
    return { first, tamed, saddled, seated, ...(await ride(bot, got, e)) }
  }
}

async function camel(bot, got) {
  const e = await summonAdult(bot, 'camel')
  await use(bot, e, 'saddle')
  const saddled = saddleBit(got, e)
  const seated = await mount(bot, got, e)
  return { saddled, seated, ...(await ride(bot, got, e)) }
}

async function llama(bot, got) {
  const e = await summonAdult(bot, 'llama')
  await mount(bot, got, e)
  const first = got.carriedMe.has(e.id)
  const tamed = await tame(bot, got, e)
  const off = mounted(bot, got, e) ? await getOff(bot, got, e) : true
  return { first, tamed, off }
}

const SCENARIOS = {
  pig: baited('pig', 'carrot_on_a_stick', 17),
  strider: baited('strider', 'warped_fungus_on_a_stick', 19),
  horse: steed('horse'),
  donkey: steed('donkey'),
  mule: steed('mule'),
  camel,
  llama,
}

run(async (bot, facts) => {
  const only = process.argv[4]
  const got = listen(bot)
  await bot.cmd('difficulty easy')
  await bot.cmd('gamerule doMobSpawning false')
  await bot.cmd('gamerule doDaylightCycle false')
  await bot.cmd('gamerule doWeatherCycle false')
  for (const [name, scenario] of Object.entries(SCENARIOS)) {
    if (only && name !== only) continue
    await reset(bot)
    facts[name] = await scenario(bot, got)
  }
  await reset(bot)
}, 900000)
