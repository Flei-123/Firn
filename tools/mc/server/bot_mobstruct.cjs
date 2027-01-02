'use strict'
// What spawns naturally inside vanilla structures: swamp hut, ocean monument, pillager outpost, nether fortress.
// `node bot_mobstruct.cjs host port <first|restart> [sites.json]`. Without a sites file the structures are located by
// command (vanilla) and reported, so the other server is sent to the same places.
const fs = require('fs')
const { run } = require('./mob_kit.cjs')

const MONSTERS = ['blaze', 'creeper', 'drowned', 'enderman', 'ghast', 'guardian', 'husk', 'magma_cube', 'phantom', 'piglin',
  'pillager', 'skeleton', 'slime', 'spider', 'stray', 'witch', 'wither_skeleton', 'zombie', 'zombie_villager', 'zombified_piglin']
const LIMIT = 9000
const CLEAR_EVERY = 100

// `core` is a box safely inside the structure, relative in x and z to the located corner and absolute in y.
const SITES = {
  swamp_hut: { dimension: 'overworld', hover: 110, core: [0, 6, 64, 69, 0, 6], enough: 2 },
  monument: { dimension: 'overworld', hover: 96, core: [-20, 20, 39, 61, -20, 20], enough: 6 },
  pillager_outpost: { dimension: 'overworld', hover: 125, core: [-12, 12, 64, 110, -12, 12], enough: 3 },
  fortress: { dimension: 'the_nether', hover: 118, seek: ['blaze', 'wither_skeleton'] },
}
const PHASES = { first: ['swamp_hut', 'monument', 'pillager_outpost', 'fortress'], restart: ['monument', 'fortress'] }

const [phase, sitesFile] = process.argv.slice(4)
// The places the recording of the first server names, as "x z" per structure.
function known(name) {
  if (!sitesFile) return null
  const [x, z] = JSON.parse(fs.readFileSync(sitesFile, 'utf8')).facts.sites_first[name].split(' ').map(Number)
  return { x, z }
}

function coordinates(component) {
  if (!component || typeof component !== 'object') return null
  if (component.translate === 'chat.coordinates') {
    return component.with.map((part) => Number(typeof part === 'object' ? part.text : part))
  }
  for (const child of Object.values(component)) {
    const found = coordinates(child)
    if (found) return found
  }
  return null
}

async function locate(bot, name) {
  let found = null
  const listen = (d) => { found = found || coordinates(JSON.parse(d.content)) }
  bot.client.on('system_chat', listen)
  await bot.cmd(`execute in minecraft:${SITES[name].dimension} run locate structure minecraft:${name}`)
  await bot.until(() => found, 2400)
  bot.client.removeListener('system_chat', listen)
  if (!found) throw new Error(`cannot locate ${name}`)
  return { x: found[0], z: found[2] }
}

function inside(core, at, e) {
  const [x0, x1, y0, y1, z0, z1] = core
  return e.x >= at.x + x0 && e.x <= at.x + x1 + 1 && e.y >= y0 && e.y <= y1 + 1 && e.z >= at.z + z0 && e.z <= at.z + z1 + 1
}

// The monster species that appear at the site, and how many spawns counted.
async function watch(bot, site, at) {
  const names = new Set()
  let count = 0
  const listen = (d) => {
    const name = (bot.data.entities[d.type] || {}).name
    if (!MONSTERS.includes(name) || (site.core && !inside(site.core, at, d))) return
    names.add(name)
    count += 1
  }
  bot.client.on('spawn_entity', listen)
  await bot.cmd('gamerule doMobSpawning true')
  const done = () => (site.seek ? site.seek.every((n) => names.has(n)) : count >= site.enough)
  for (let waited = 0; waited < LIMIT && !done(); waited += CLEAR_EVERY) {
    await bot.until(done, CLEAR_EVERY)
    // Frees the mob cap, which the caves around the structure would otherwise fill.
    if (!done()) await bot.cmd('kill @e[type=!player]')
  }
  bot.client.removeListener('spawn_entity', listen)
  await bot.cmd('gamerule doMobSpawning false')
  process.stderr.write(`seen ${[...names].join(',')} in ${count} spawns\n`)
  return { names, count }
}

async function visit(bot, name, at) {
  const site = SITES[name]
  await bot.cmd(`execute in minecraft:${site.dimension} run tp MobBot ${at.x} ${site.hover} ${at.z}`, 2000)
  await bot.ticks(200)
  await bot.cmd('kill @e[type=!player]', 1500)
  const got = await watch(bot, site, at)
  if (site.seek) return Object.fromEntries(site.seek.map((n) => [n, got.names.has(n)]))
  return { spawned: got.count > 0, monsters: [...got.names].sort().join(' ') }
}

run(async (bot, facts) => {
  await bot.cmd('difficulty hard')
  await bot.cmd('gamerule doMobSpawning false')
  await bot.cmd('gamerule doDaylightCycle false')
  await bot.cmd('gamerule doWeatherCycle false')
  await bot.cmd('time set midnight')
  await bot.cmd('gamemode creative MobBot', 500)
  const sites = {}
  for (const name of PHASES[phase]) {
    sites[name] = known(name) || await locate(bot, name)
    process.stderr.write(`${name} at ${sites[name].x} ${sites[name].z}\n`)
    const label = phase === 'restart' ? `${name}_after_restart` : name
    facts[label] = await visit(bot, name, sites[name])
  }
  // The judge compares every group, so equal places are a fact too.
  facts[`sites_${phase}`] = Object.fromEntries(Object.entries(sites).map(([name, at]) => [name, `${at.x} ${at.z}`]))
}, 2400000)
