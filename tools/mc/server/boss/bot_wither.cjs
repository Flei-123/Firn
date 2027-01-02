'use strict'
// The wither from its three skulls to the star, and across a restart. `node bot_wither.cjs host port <fight|restart>`.
const { run } = require('../mob_kit.cjs')
const { bossBars } = require('./boss_kit.cjs')

const META_INVULNERABLE = 19
// The two servers generate different overworlds: the arena is a platform high above both.
const FLOOR = 150
const round = (v) => Math.round(v * 100) / 100
const alive = (bot, species) => bot.of(species).filter((e) => !e.gone)
const hurt = (bot, amount) =>
  bot.cmd(`damage @e[type=wither,limit=1] ${amount} minecraft:player_attack by ${bot.client.username}`, 1200)

// Soul sand in a T with three skulls on it; the last skull is placed by hand.
async function build(bot) {
  process.stderr.write('build\n')
  const g = FLOOR
  await bot.cmd(`tp ${bot.client.username} 5.5 ${g} 3.5`, 1500)
  await bot.cmd(`fill -3 ${g - 1} -8 13 ${g - 1} 8 minecraft:stone`, 600)
  for (const [x, y] of [[5, g], [4, g + 1], [5, g + 1], [6, g + 1]]) await bot.cmd(`setblock ${x} ${y} 0 minecraft:soul_sand`)
  for (const x of [4, 6]) await bot.cmd(`setblock ${x} ${g + 2} 0 minecraft:wither_skeleton_skull`)
  await bot.cmd(`tp ${bot.client.username} 5.5 ${g} 3.5`, 600)
  await bot.hold('wither_skeleton_skull')
  bot.client.write('block_place', { hand: 0, location: { x: 5, y: g + 1, z: 0 }, direction: 1, cursorX: 0.5, cursorY: 1, cursorZ: 0.5, insideBlock: false, sequence: 0 })
  await bot.until(() => alive(bot, 'wither').length, 100)
  process.stderr.write(`built ${alive(bot, 'wither').length}\n`)
}

async function arrival(bot, bars) {
  let invulnerable
  bot.client.on('entity_metadata', (d) => {
    for (const m of d.metadata) if (m.key === META_INVULNERABLE && typeof m.value === 'number' && m.value > 0) invulnerable = Math.max(invulnerable || 0, m.value)
  })
  await build(bot)
  // asked at once: a lagging server catches up in bursts, so a fixed wait says little about the bar
  const low = await bot.until(() => bars.first() && bars.first().health > 0 && bars.first().health < 0.5, 40)
  await bot.ticks(40)
  const bar = bars.first() || {}
  const w = alive(bot, 'wither')[0]
  const got = {
    withers: alive(bot, 'wither').length, title: JSON.parse(bar.title || '{}').translate, color: bar.color, flags: bar.flags,
    rising: !!low, longArrival: invulnerable > 150, y: w && round(w.y - FLOOR),
  }
  await hurt(bot, 50)
  got.untouchableWhileArriving = bars.first().health >= bar.health
  await bot.ticks(220)
  got.fullAfterArrival = bars.first().health === 1
  return got
}

async function fight(bot) {
  const skulls = []
  bot.client.on('spawn_entity', (d) => { if (d.type === bot.data.entitiesByName.wither_skull.id) skulls.push(d.entityId) })
  await bot.cmd(`gamemode survival ${bot.client.username}`)
  await bot.cmd(`effect give ${bot.client.username} minecraft:resistance 60 4`)
  await bot.until(() => skulls.length, 300)
  await bot.cmd(`gamemode creative ${bot.client.username}`)
  const w = alive(bot, 'wither')[0]
  return { shootsSkulls: skulls.length > 0, fliesUp: w.y > FLOOR + 1 }
}

async function wound(bot, bars) {
  const before = bars.first().health
  await hurt(bot, 100)
  return { lostAboutAQuarter: before - bars.first().health > 0.2 && before - bars.first().health < 0.4 }
}

async function die(bot, bars) {
  const items = []
  const star = bot.data.itemsByName.nether_star.id
  bot.client.on('entity_metadata', (d) => { for (const m of d.metadata) if (m.value && m.value.itemId === star) items.push(d.entityId) })
  await hurt(bot, 10000)
  const gone = await bot.until(() => !alive(bot, 'wither').length, 100)
  await bot.ticks(40)
  return { gone: !!gone, bars: bars.count(), star: new Set(items).size }
}

const STAGES = {
  async fight(bot, facts, bars) {
    await bot.cmd('difficulty normal')
    await bot.cmd('gamerule doMobSpawning false')
    await bot.cmd('gamerule mobGriefing false')
    await bot.cmd('time set midnight')
    await bot.cmd('kill @e[type=!player]', 800)
    const steps = [['arrival', () => arrival(bot, bars)], ['fight', () => fight(bot)], ['wound', () => wound(bot, bars)],
      ['death', () => die(bot, bars)]]
    for (const [name, step] of steps) {
      facts[name] = await step()
      process.stderr.write(`${name} ${JSON.stringify(facts[name])}\n`)
    }
    // a second one, left wounded for the restart
    await bot.cmd('kill @e[type=!player]', 800)
    await build(bot)
    await bot.ticks(280)
    await hurt(bot, 100)
    facts.left = { lost: 1 - bars.first().health > 0.2 }
  },
  async restart(bot, facts, bars) {
    // bars sent while joining are past before the scenario listens: leave and come back
    await bot.cmd(`execute in minecraft:the_nether run tp ${bot.client.username} 0 70 0`, 500)
    await bot.ticks(60)
    await bot.cmd(`execute in minecraft:overworld run tp ${bot.client.username} 5.5 ${FLOOR} 3.5`, 1500)
    await bot.until(() => bars.first() && alive(bot, 'wither').length, 600)
    await bot.ticks(60)
    const bar = bars.first() || {}
    // it heals one point a second, so the exact value depends on how long the restart took
    facts.restart = { withers: alive(bot, 'wither').length, bars: bars.count(), stillWounded: bar.health > 0.5 && bar.health < 0.95 }
  },
}

run(async (bot, facts) => {
  const bars = bossBars(bot)
  await STAGES[process.argv[4]](bot, facts, bars)
}, 900000)
