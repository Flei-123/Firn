'use strict'
// The whole dragon fight, and what is left of it after a restart. `node bot_dragon.cjs host port <fight|restart>`.
const { run } = require('../mob_kit.cjs')
const { bossBars, blockChanges, probe, enterEnd } = require('./boss_kit.cjs')

const ALL_CRYSTALS = 10
const round = (v) => Math.round(v * 1000) / 1000
const alive = (bot, species) => bot.of(species).filter((e) => !e.gone)
const hurtDragon = (bot, amount) =>
  bot.cmd(`execute in minecraft:the_end run damage @e[type=ender_dragon,limit=1] ${amount} minecraft:player_attack by ${bot.client.username}`, 1500)

// The bar right after a hit of 50, before the crystals heal the dragon again.
async function firstDrop(bot, bars) {
  const mark = bars.log.length
  await hurtDragon(bot, 50)
  const lower = bars.log.slice(mark).filter((d) => d.action === 2).map((d) => d.health)
  return lower.length ? round(Math.min(...lower)) : undefined
}

async function arrive(bot, bars) {
  await enterEnd(bot)
  await bot.until(() => bars.first() && alive(bot, 'ender_dragon').length, 600)
  await bot.ticks(100)
  const bar = bars.first() || {}
  return {
    title: JSON.parse(bar.title || '{}').translate, color: bar.color, dividers: bar.dividers, flags: bar.flags, progress: bar.health,
    bars: bars.count(), dragons: alive(bot, 'ender_dragon').length, crystals: alive(bot, 'end_crystal').length,
  }
}

async function flies(bot) {
  const d = alive(bot, 'ender_dragon')[0]
  const start = { x: d.x, z: d.z }
  let far = 0
  for (let i = 0; i < 20; i++) {
    await bot.ticks(20)
    far = Math.max(far, Math.hypot(d.x - start.x, d.z - start.z))
  }
  return { leavesItsPlace: far > 20, staysNearTheIsland: Math.hypot(d.x, d.z) < 200 }
}

async function podium(bot, changes) {
  const rim = await probe(bot, changes, 3, 0, 'bedrock')
  const pillar = await probe(bot, changes, 0, 0, 'bedrock')
  bot.state.floor = rim[0]
  return { floor: rim.join(), pillar: pillar.join() }
}

async function breakCrystal(bot, bars) {
  const crystal = alive(bot, 'end_crystal').sort((a, b) => a.x - b.x || a.z - b.z)[0]
  await bot.cmd(`execute in minecraft:the_end run tp ${bot.client.username} ${crystal.x + 1.5} ${crystal.y} ${crystal.z}`, 800)
  bot.attack(crystal)
  const gone = await bot.until(() => crystal.gone, 60)
  await enterEnd(bot)
  return { gone: !!gone, crystals: alive(bot, 'end_crystal').length, barStays: bars.count() }
}

async function wound(bot, bars) {
  return { progress: await firstDrop(bot, bars) }
}

async function die(bot, bars, changes) {
  const orbs = []
  bot.client.on('spawn_entity_experience_orb', (d) => orbs.push(d.count))
  changes.clear()
  await hurtDragon(bot, 10000)
  const gone = await bot.until(() => !alive(bot, 'ender_dragon').length, 1600)
  await bot.ticks(60)
  const gateways = [...changes].filter(([, name]) => name === 'end_gateway').map(([at]) => at)
  const floor = bot.state.floor
  return {
    gone: !!gone, bars: bars.count(), experience: orbs.length > 0, gateway: gateways.join(';'),
    portal: (await probe(bot, changes, 1, 0, 'end_portal')).join() === String(floor),
    egg: (await probe(bot, changes, 0, 0, 'dragon_egg')).join(),
  }
}

async function setCrystal(bot, x, y, z) {
  bot.client.write('block_place', { hand: 0, location: { x, y, z }, direction: 1, cursorX: 0.5, cursorY: 1, cursorZ: 0.5, insideBlock: false, sequence: 0 })
  await bot.ticks(10)
}

async function respawn(bot, bars) {
  const floor = bot.state.floor
  // the dragon's experience lies on the podium and would block the crystals
  await bot.cmd('execute in minecraft:the_end run kill @e[type=experience_orb]', 800)
  await bot.hold('end_crystal')
  for (const [x, z] of [[3, 0], [-3, 0], [0, 3], [0, -3]]) {
    await bot.cmd(`execute in minecraft:the_end run tp ${bot.client.username} ${x * 1.6 + 0.5} ${floor + 2} ${z * 1.6 + 0.5}`, 500)
    await setCrystal(bot, x, floor, z)
  }
  await enterEnd(bot)
  const back = await bot.until(() => alive(bot, 'ender_dragon').length, 1600)
  await bot.ticks(150)
  const bar = bars.first() || {}
  return { back: !!back, bars: bars.count(), progress: bar.health, crystals: alive(bot, 'end_crystal').length }
}

const STAGES = {
  async fight(bot, facts, bars, changes) {
    await bot.cmd('gamerule doMobSpawning false')
    await bot.cmd('gamerule mobGriefing false')
    const steps = [['arrive', () => arrive(bot, bars)], ['flight', () => flies(bot)], ['podium', () => podium(bot, changes)],
      ['crystal', () => breakCrystal(bot, bars)], ['wound', () => wound(bot, bars)], ['death', () => die(bot, bars, changes)],
      ['respawn', () => respawn(bot, bars)]]
    for (const [name, step] of steps) {
      facts[name] = await step()
      process.stderr.write(`${name} ${JSON.stringify(facts[name])}\n`)
    }
    // leave a wounded dragon behind for the restart
    facts.respawn.wounded = await firstDrop(bot, bars)
  },
  async restart(bot, facts, bars) {
    // bars sent while joining are past before the scenario listens: leave and come back
    await bot.cmd(`execute in minecraft:overworld run tp ${bot.client.username} 0 100 0`, 500)
    // the server looks for viewers every 20 ticks: server ticks, as a loaded server falls behind the clock
    await bot.ticks(60)
    await enterEnd(bot)
    await bot.until(() => bars.first() && alive(bot, 'ender_dragon').length, 600)
    await bot.ticks(200)
    facts.restart = {
      dragons: alive(bot, 'ender_dragon').length, bars: bars.count(), progress: bars.first() && round(bars.first().health),
      crystals: alive(bot, 'end_crystal').length >= ALL_CRYSTALS,
    }
  },
}

run(async (bot, facts) => {
  const bars = bossBars(bot)
  const changes = blockChanges(bot)
  await STAGES[process.argv[4]](bot, facts, bars, changes)
}, 900000)
