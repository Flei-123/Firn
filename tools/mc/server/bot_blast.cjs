'use strict'
// Explosions: what a blast costs at two distances and behind a wall, how it throws the bot, lighting TNT and a bed where beds blow up.
const { run, NAME } = require('./vitals_bot.cjs')

const HOTBAR = 36
// Fuse of 80 ticks plus time to fall in.
const FUSE_TICKS = 100

async function room(b) {
  await b.cmd(`fill ~-2 ~-1 ~-2 ~8 ~-1 ~2 obsidian`, 200)
}

async function boom(b, name, command) {
  await b.mark(name)
  await b.cmd(command, 0)
  await b.ticks(FUSE_TICKS)
  await b.reset()
}

async function byCommand(b) {
  await boom(b, 'tnt at five', 'summon tnt ~5 ~ ~')
  await boom(b, 'tnt at two', 'summon tnt ~2 ~ ~')
  await b.cmd('fill ~2 ~ ~-2 ~2 ~2 ~2 obsidian', 200)
  await boom(b, 'tnt behind a wall', 'summon tnt ~4 ~ ~')
  await b.cmd('fill ~2 ~ ~-2 ~2 ~2 ~2 air', 200)
}

// The TNT itself is out of reach, the crystal is not: a crystal destroyed by a blast does not explode.
async function chain(b) {
  await b.mark('crystal destroyed by tnt')
  await b.cmd('summon end_crystal ~6 ~ ~', 200)
  await b.cmd('summon tnt ~9 ~ ~', 0)
  await b.ticks(FUSE_TICKS)
  await b.reset()
}

// What the client is told broke: the block beside the TNT goes, the obsidian between it and the player stays.
async function crater(b) {
  b.rebase()
  await b.cmd(`setblock ${b.at(6, 0, 0)} dirt`, 50)
  await b.cmd(`setblock ${b.at(4, 0, 0)} obsidian`, 100)
  b.probe({ beside: [6, 0, 0], shield: [4, 0, 0] })
  await b.mark('crater')
  await b.cmd('summon tnt ~5 ~ ~', 0)
  await b.ticks(FUSE_TICKS)
  b.probe(null)
  await b.cmd(`setblock ${b.at(4, 0, 0)} air`, 100)
  await b.reset()
}

// Anchors only hold in the nether. Far from the spawn point, so that none of its fire reaches the respawned player.
async function anchor(b) {
  await b.travel(30, 0, 0, { steps: 90, onGround: true })
  await b.sleep(1000)
  b.rebase()
  await b.cmd(`setblock ${b.at(3, 0, 0)} respawn_anchor[charges=1]`, 200)
  await b.mark('respawn anchor in the overworld')
  await b.place(3, 0, 0, 4)
  await b.ticks(40)
  await b.respawn()
  await b.cmd('gamemode survival')
}

async function lit(b) {
  b.rebase()
  await b.cmd(`setblock ${b.at(3, 0, 0)} tnt`, 100)
  await b.cmd('gamemode creative')
  await b.give(HOTBAR, 'flint_and_steel')
  await b.cmd('gamemode survival')
  await b.held(0)
  await b.mark('lit by flint and steel')
  await b.place(3, 0, 0, 4)
  await b.ticks(FUSE_TICKS)
  await b.reset()
}

async function redstone(b) {
  b.rebase()
  await b.cmd(`setblock ${b.at(3, 0, 0)} tnt`, 100)
  await b.mark('lit by redstone')
  await b.cmd(`setblock ${b.at(3, 0, 1)} redstone_block`, 0)
  await b.ticks(FUSE_TICKS)
  await b.reset()
}

async function creative(b) {
  await b.cmd('gamemode creative')
  await b.mark('creative player')
  await b.cmd('summon tnt ~3 ~ ~', 0)
  await b.ticks(FUSE_TICKS)
  await b.cmd('gamemode survival')
}

run(async (b) => {
  b.watch('settle', true)
  for (const rule of ['spawnRadius 0', 'naturalRegeneration false', 'doFireTick false', 'keepInventory true']) await b.cmd(`gamerule ${rule}`)
  await b.reset()
  await room(b)
  await byCommand(b)
  await chain(b)
  await crater(b)
  await lit(b)
  await redstone(b)
  await anchor(b)
  await creative(b)
}, 200000)
