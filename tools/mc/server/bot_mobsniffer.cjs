'use strict'
// The sniffer's digging. `node bot_mobsniffer.cjs host port [scenario,...]`.
const { run } = require('./mob_kit.cjs')
const { reset } = require('./mob_watch.cjs')

const STATE_KEY = 17
// Vanilla Sniffer.State ordinals.
const STATE = { sniffing: 3, searching: 4, digging: 5, rising: 6 }
const SEEDS = new Set(['torchflower_seeds', 'pitcher_pod'])
// Long enough for the sniff lottery to come up on both servers.
const DIG_LIMIT = 3000
const AFTER = 800

// Every state the sniffer is sent, with the tick it arrived.
function states(bot) {
  const seen = []
  bot.client.on('entity_metadata', (d) => {
    for (const m of d.metadata) if (m.key === STATE_KEY) seen.push({ id: d.entityId, state: Number(m.value), tick: bot.now() })
  })
  return (e, state) => seen.find((s) => s.id === e.id && s.state === state)
}

const count = (bot, mark) => bot.since(mark, 'item').filter((ev) => SEEDS.has(ev.value.name)).length

// A glass pen keeps it on the ground under test.
async function pen(bot) {
  const g = bot.state.ground
  await bot.cmd(`fill -7 ${g} -7 7 ${g + 2} 7 minecraft:glass`, 300)
  await bot.cmd(`fill -6 ${g} -6 6 ${g + 2} 6 minecraft:air`, 300)
}

async function digs(bot) {
  const at = states(bot)
  const g = bot.state.ground
  await pen(bot)
  const mark = bot.mark()
  const e = await bot.summon('sniffer', 3.5, g, 0.5)
  await bot.until(() => at(e, STATE.rising), DIG_LIMIT)
  const dig = at(e, STATE.digging)
  const rise = at(e, STATE.rising)
  if (!dig || !rise) return { dug: false }
  await bot.ticks(AFTER)
  const drop = bot.since(mark, 'item').find((ev) => SEEDS.has(ev.value.name))
  const length = rise.tick - dig.tick
  return {
    dug: true,
    sniffedFirst: !!at(e, STATE.sniffing) && at(e, STATE.sniffing).tick < dig.tick,
    searched: !!at(e, STATE.searching),
    digLasts: length > 140 && length < 200,
    dropsWhileDigging: !!drop && drop.tick - dig.tick > 90 && drop.tick - dig.tick < 150,
    seeds: count(bot, mark),
  }
}

// A new sniffer beside the ones already known.
async function newcomer(bot, make) {
  const known = new Set(bot.of('sniffer').map((s) => s.id))
  await make()
  return bot.until(() => bot.of('sniffer').find((s) => !known.has(s.id)), 60)
}

// On stone nothing is ever dug.
async function onStone(bot) {
  const at = states(bot)
  const g = bot.state.ground
  await pen(bot)
  // The floor reaches under the walls, so that no head pokes out over grass.
  await bot.cmd(`fill -9 ${g - 1} -9 9 ${g - 1} 9 minecraft:stone`, 400)
  const e = await newcomer(bot, () => bot.cmd(`summon minecraft:sniffer 3.5 ${g} 0.5`, 300))
  await bot.ticks(1200)
  await bot.cmd(`fill -9 ${g - 1} -9 9 ${g - 1} 9 minecraft:grass_block`, 400)
  return { there: !!e, dug: !!e && !!at(e, STATE.digging) }
}

// A spawn egg on a grown one makes a baby, which never digs.
async function baby(bot) {
  const at = states(bot)
  const g = bot.state.ground
  await pen(bot)
  const adult = await newcomer(bot, () => bot.cmd(`summon minecraft:sniffer 3.5 ${g} 0.5`, 300))
  await bot.hold('sniffer_spawn_egg')
  await bot.stand(adult.x - 1.5, g, adult.z, -90)
  const e = await newcomer(bot, async () => bot.interact(adult))
  await bot.hold(null)
  await bot.ticks(1200)
  return { there: !!e, dug: !!e && !!at(e, STATE.digging) }
}

const SCENARIOS = { digs, onStone, baby }

run(async (bot, facts) => {
  const only = process.argv[4]
  await bot.cmd('difficulty normal')
  await bot.cmd('gamerule doMobSpawning false')
  await bot.cmd('gamerule doDaylightCycle false')
  await bot.cmd('gamerule doWeatherCycle false')
  for (const [name, scenario] of Object.entries(SCENARIOS)) {
    if (only && !only.split(',').includes(name)) continue
    await reset(bot)
    facts[name] = await scenario(bot)
  }
  await reset(bot)
}, 900000)
