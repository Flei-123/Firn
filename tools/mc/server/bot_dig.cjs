'use strict'
// Survival digging: finished in time, finished too early (the server finishes later), given up, with and without the fitting tool;
// an observer sees the cracks.
const { run } = require('./vitals_bot.cjs')

const HOTBAR = 36
const START = 0
const CANCEL = 1
const FINISH = 2

async function prepare(b, block, tool) {
  await b.cmd('gamemode creative')
  await b.give(HOTBAR, tool || 'air', tool ? 1 : 0)
  await b.cmd('gamemode survival')
  await b.cmd(`setblock ${b.at(2, 0, 0)} ${block}`, 1200)
}

function watch(b, on) {
  b.watch('watchBlocks', on)
  b.watch('watchDrops', on)
}

// Finish after `holdMs`; a second section shows what still happens afterwards.
async function dig(b, name, block, tool, holdMs, laterMs) {
  await prepare(b, block, tool)
  watch(b, true)
  await b.mark(name)
  await b.dig(START, 2, 0, 0)
  await b.sleep(holdMs)
  await b.dig(FINISH, 2, 0, 0)
  await b.sleep(150)
  await b.mark(`${name}, later`)
  await b.sleep(laterMs)
  watch(b, false)
}

async function giveUp(b) {
  await prepare(b, 'dirt')
  watch(b, true)
  await b.mark('give up')
  await b.dig(START, 2, 0, 0)
  await b.sleep(300)
  await b.dig(CANCEL, 2, 0, 0)
  await b.sleep(1500)
  watch(b, false)
  await b.cmd(`setblock ${b.at(2, 0, 0)} air`)
}

run(async (b) => {
  b.watch('settle', true)
  await b.observer('VitEye')
  await b.reset()
  b.rebase()
  await dig(b, 'dirt in time', 'dirt', null, 900, 500)
  await dig(b, 'dirt too early', 'dirt', null, 100, 1500)
  await giveUp(b)
  await dig(b, 'stone with pickaxe', 'stone', 'wooden_pickaxe', 1300, 800)
  await dig(b, 'stone by hand too early', 'stone', null, 1500, 7500)
  await dig(b, 'obsidian hopeless', 'obsidian', 'wooden_pickaxe', 1000, 1000)
  await b.cmd(`setblock ${b.at(2, 0, 0)} air`)
  await dig(b, 'plant at once', 'dandelion', null, 0, 2000)
}, 180000)
