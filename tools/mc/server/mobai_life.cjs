'use strict'
// Living scenarios: breeding, tempting, following a parent, egg laying, the dangers of the world, sun and a zombie's bite.

const EGG_CHICKENS = 40
// A hen lays after 6000..12000 ticks, so the pen is watched well past the first limit.
const EGG_TICKS = 8000
const BURN_ZOMBIES = 12

const dist = (a, b) => Math.hypot(a.x - b.x, a.z - b.z)
// Each loss of health of a new mob since `mark`.
function losses(bot, mark, id, full, kind = 'health') {
  const out = []
  let health = full
  for (const e of bot.since(mark, kind, id)) {
    if (e.value < health) out.push({ lost: health - e.value, tick: e.tick })
    health = e.value
  }
  return out
}

// Hollow box of stone around the block (x, z), `height` blocks high.
async function pit(bot, x, z, height, block = 'stone') {
  const y = bot.state.ground
  for (const [dx, dz] of [[1, 0], [-1, 0], [0, 1], [0, -1], [1, 1], [-1, -1], [1, -1], [-1, 1]]) {
    for (let dy = 0; dy < height; dy++) await bot.cmd(`setblock ${x + dx} ${y + dy} ${z + dz} minecraft:${block}`, 40)
  }
}

async function eggStart(bot) {
  const y = bot.state.ground
  await bot.goto(0, 30)
  for (const [a, b] of [[[-6, 34], [6, 34]], [[-6, 46], [6, 46]], [[-6, 34], [-6, 46]], [[6, 34], [6, 46]]]) {
    await bot.cmd(`fill ${a[0]} ${y} ${a[1]} ${b[0]} ${y + 1} ${b[1]} minecraft:stone`)
  }
  for (let i = 0; i < EGG_CHICKENS; i++) await bot.summon('chicken', -4 + (i % 8), y, 36 + Math.floor(i / 8) * 2)
  return { start: bot.now(), mark: bot.mark() }
}

async function eggEnd(bot, facts, begun) {
  await bot.goto(0, 30)
  await bot.ticks(Math.max(0, begun.start + EGG_TICKS - bot.now()))
  const laid = bot.since(begun.mark, 'item').filter((e) => e.value.name === 'egg')
  facts.eggs = { laid: laid.reduce((n, e) => n + e.value.count, 0), ticks: bot.now() - begun.start }
}

async function breed(bot, facts) {
  const x = -30
  const z = -30
  await bot.goto(x, z)
  const a = await bot.summon('cow', x + 2, bot.state.ground, z)
  const b = await bot.summon('cow', x + 2, bot.state.ground, z + 1)
  await bot.hold('wheat')
  const babies = new Set(bot.of('cow').filter((c) => c.baby).map((c) => c.id))
  const mark = bot.mark()
  bot.interact(a)
  await bot.ticks(2)
  bot.interact(b)
  const fed = bot.now()
  const baby = await bot.until(() => bot.of('cow').find((c) => c.baby && !babies.has(c.id)), 400)
  const born = () => bot.of('cow').filter((c) => c.baby && !babies.has(c.id)).length
  const hearts = (id) => bot.since(mark, 'status', id).filter((e) => e.value === 18).length
  facts.breed = { hearts: hearts(a.id) > 0 && hearts(b.id) > 0, born: !!baby, ticks: baby ? bot.now() - fed : -1 }
  await bot.ticks(20)
  facts.breed.calves = born()
  // One entry per orb: the server may announce an orb again.
  facts.breed.xp = [...new Map(bot.since(mark, 'orb').map((e) => [e.id, e.value])).values()].reduce((s, v) => s + v, 0)
  const again = bot.mark()
  await bot.stand(a.x - 1.5, bot.state.ground, a.z, -90)
  bot.interact(a)
  await bot.ticks(20)
  facts.breed.againHearts = bot.since(again, 'status', a.id).some((e) => e.value === 18)
}

async function tempt(bot, facts) {
  const z = -30
  await bot.goto(0, z)
  const cow = await bot.summon('cow', 8, bot.state.ground, z)
  await bot.hold('wheat')
  await bot.stand(0.5, bot.state.ground, z + 0.5)
  await bot.ticks(240)
  facts.tempt = dist(cow, bot.state.pos)
  await bot.hold(null)
}

// A calf made next to its mother, which then dies: it has to walk to the only other cow, penned seven blocks away.
// Longer than the hundred ticks an animal remembers who hurt it.
const PANIC_TICKS = 120

async function follow(bot, facts) {
  const z = -30
  await bot.goto(30, z)
  await pit(bot, 36, z, 2)
  const penned = await bot.summon('cow', 36.5, bot.state.ground, z + 0.5)
  const mother = await bot.summon('cow', 29.5, bot.state.ground, z + 0.5)
  await bot.hold('cow_spawn_egg')
  await bot.stand(mother.x - 1.5, bot.state.ground, mother.z, -90)
  const known = new Set(bot.of('cow').map((c) => c.id))
  bot.interact(mother)
  const calf = await bot.until(() => bot.of('cow').find((c) => !known.has(c.id) && c.baby), 60)
  facts.follow = { calf: !!calf }
  if (!calf) return
  await bot.hold('netherite_sword')
  await bot.kill(mother)
  // The calf ran along with its fleeing mother or panics from a sweep, maybe out of the eight blocks in which it looks for the next cow.
  await bot.ticks(PANIC_TICKS)
  await bot.goto(calf.x, calf.z)
  await bot.cmd(`tp @e[type=cow,limit=1,sort=nearest] 30.5 ${bot.state.ground} ${z + 0.5}`, 200)
  facts.follow.before = dist(calf, penned)
  await bot.ticks(240)
  facts.follow.after = dist(calf, penned)
}

async function fall(bot, facts) {
  const x = -30
  const z = 30
  await bot.goto(x, z)
  facts.fall = {}
  for (const [species, height] of [['pig', 10], ['cow', 6], ['zombie', 8], ['chicken', 12]]) {
    const mob = await bot.summon(species, x + 3, bot.state.ground + height, z)
    await bot.ticks(80)
    facts.fall[species] = mob.health === undefined ? 'full' : mob.health
  }
}

// Health lost and when, in a pit holding `block`; afterwards the block is taken away again.
async function burnIn(bot, x, z, block, inside, after) {
  const y = bot.state.ground
  await pit(bot, x, z, 2)
  // The cow is there first: vanilla never sets a summoned mob that starts inside the flames alight.
  const mob = await bot.summon('cow', x + 0.5, y, z + 0.5)
  await bot.ticks(20)
  const mark = bot.mark()
  await bot.cmd(`setblock ${x} ${y} ${z} minecraft:${block}`)
  const start = bot.now()
  await bot.ticks(inside)
  await bot.cmd(`setblock ${x} ${y} ${z} minecraft:air`)
  const removed = bot.now()
  await bot.ticks(after)
  const lost = losses(bot, mark, mob.id, 10).map((d) => ({ lost: d.lost, tick: d.tick - start, after: d.tick > removed + 2 }))
  return { lost, dead: bot.dead(mob) }
}

async function hazards(bot, facts) {
  const z = 30
  await bot.goto(30, z)
  facts.fire = await burnIn(bot, 36, z, 'fire', 30, 220)
  facts.lava = await burnIn(bot, 26, z, 'lava', 60, 40)
  const y = bot.state.ground
  await pit(bot, 31, z + 6, 3)
  for (const dy of [0, 1]) await bot.cmd(`setblock 31 ${y + dy} ${z + 6} minecraft:water`, 60)
  await bot.cmd(`setblock 31 ${y + 2} ${z + 6} minecraft:stone`, 60)
  const mark = bot.mark()
  const cow = await bot.summon('cow', 31.5, y, z + 6.5)
  const start = bot.now()
  await bot.ticks(400)
  facts.drown = losses(bot, mark, cow.id, 10).map((d) => ({ lost: d.lost, tick: d.tick - start }))
}

async function cooked(bot, facts) {
  const x = 36
  const z = 22
  await bot.goto(30, z)
  await pit(bot, x, z, 2)
  await bot.cmd(`setblock ${x} ${bot.state.ground} ${z} minecraft:fire`)
  const pig = await bot.summon('pig', x + 0.5, bot.state.ground, z + 0.5)
  await bot.ticks(15)
  await bot.hold('netherite_sword')
  const mark = bot.mark()
  await bot.stand(x - 1.5, bot.state.ground + 2, z + 0.5, -90)
  for (let i = 0; i < 4 && !bot.dead(pig); i++) { bot.attack(pig); await bot.ticks(13) }
  await bot.ticks(10)
  facts.cooked = bot.since(mark, 'item').map((e) => e.value.name)
}

async function sun(bot, facts) {
  const y = bot.state.ground
  await bot.goto(0, -40)
  // Walled in and lidded, so it cannot stroll out into the sun.
  await pit(bot, 10, -46, 2)
  await bot.cmd(`setblock 10 ${y + 2} -46 minecraft:stone`)
  const roofed = await bot.summon('zombie', 10.5, y, -45.5)
  await bot.cmd('time set noon')
  const open = []
  for (let i = 0; i < BURN_ZOMBIES; i++) {
    const mob = await bot.summon('zombie', -12 + i * 1.5, y, -52)
    open.push({ mob, born: bot.now() })
  }
  await bot.ticks(200)
  const lit = open.map(({ mob, born }) => {
    const first = bot.events.find((e) => e.kind === 'burning' && e.id === mob.id && e.value)
    return first ? first.tick - born : -1
  })
  facts.sun = { lit, roofed: !!roofed.burning, health: open.map(({ mob }) => (mob.health === undefined ? 20 : mob.health)) }
  await bot.cmd('time set midnight')
  // No zombie may survive into the next scenario.
  await bot.hold('netherite_sword')
  for (const mob of [...open.map((o) => o.mob), roofed]) {
    await bot.goto(mob.x, mob.z)
    await bot.kill(mob)
  }
}

async function bite(bot, facts) {
  const y = bot.state.ground
  await bot.goto(0, 0)
  await bot.cmd('gamerule naturalRegeneration false')
  await bot.cmd('gamemode survival', 500)
  await bot.ticks(70)
  const mark = bot.mark()
  const zombie = await bot.summon('zombie', 4, y, 0)
  await bot.until(() => bot.since(mark, 'own_health').filter((e) => e.value < 20).length >= 4, 300)
  facts.bite = losses(bot, mark, bot.state.me, 20, 'own_health')
  await bot.cmd('gamemode creative', 500)
  await bot.hold('netherite_sword')
  await bot.kill(zombie)
}

module.exports = { eggStart, eggEnd, breed, tempt, follow, fall, hazards, cooked, sun, bite }
