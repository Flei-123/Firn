'use strict'
// Species with rules of their own: slime and magma cube sizes and splitting, the cave spider's poison.

const COUNT = 12
const POISON = 19
// Far enough apart that a sword's sweep reaches one mob only.
const SPACING = 8
// /kill makes a big slime split, so clearing takes one pass per size.
const PASSES = 3

const alive = (bot, species) => bot.of(species).filter((e) => !bot.dead(e))
// The smallest size and its one health point are the defaults, which the server does not send.
const size = (e) => e.size || 1
const health = (e) => (e.health === undefined ? 1 : e.health)

async function clear(bot) {
  for (let i = 0; i < PASSES; i++) await bot.cmd('kill @e[type=!player]', 700)
}

async function sizes(bot, species) {
  const y = bot.state.ground
  await bot.goto(0, 0)
  await clear(bot)
  const mobs = []
  for (let i = 0; i < COUNT; i++) mobs.push(await bot.summon(species, 6.5 + (i % 4) * SPACING, y, (i >> 2) * SPACING + 0.5))
  await bot.ticks(20)
  const got = {
    sizes: [...new Set(mobs.map(size))].sort(),
    healthFits: mobs.every((e) => health(e) === size(e) * size(e)),
  }
  const big = mobs.find((e) => size(e) > 1)
  if (big) {
    const known = new Set(bot.of(species).map((e) => e.id))
    // A sword needs many hits on the big ones while they hop about; the command ends exactly this one.
    await bot.cmd(`tp MobBot ${big.x.toFixed(2)} ${y} ${big.z.toFixed(2)}`, 300)
    await bot.cmd(`kill @e[type=${species},limit=1,sort=nearest]`, 300)
    await bot.ticks(40)
    const children = bot.of(species).filter((e) => !known.has(e.id))
    // A child can be hit by the sweep before it is counted, so dead ones count too.
    got.split = { parent: size(big), dead: bot.dead(big), children: children.length, sizes: [...new Set(children.map(size))] }
  }
  await clear(bot)
  return got
}

async function caveSpider(bot) {
  const y = bot.state.ground
  await bot.goto(0, 0)
  await bot.cmd('kill @e[type=!player]', 1000)
  await bot.cmd('difficulty normal')
  await bot.cmd('gamemode survival', 500)
  const effects = []
  const listen = (d) => { if (d.entityId === bot.state.me) effects.push(d.effectId) }
  bot.client.on('entity_effect', listen)
  const spider = await bot.summon('cave_spider', 3.5, y, 0.5)
  await bot.until(() => effects.includes(POISON), 200)
  const got = { health: spider.health === undefined ? null : spider.health, poisoned: effects.includes(POISON) }
  bot.client.removeListener('entity_effect', listen)
  await bot.cmd('gamemode creative', 500)
  await bot.cmd('difficulty easy')
  await bot.cmd('effect clear MobBot')
  await bot.cmd('kill @e[type=!player]', 1000)
  return got
}

async function species(bot, facts) {
  facts.slime = await sizes(bot, 'slime')
  facts.magma = await sizes(bot, 'magma_cube')
  facts.caveSpider = await caveSpider(bot)
}

module.exports = { species }
