// SPDX-License-Identifier: MPL-2.0
// bot_box_persist.cjs <host> <port> write|read: fills the inventory and a chest, or reports what is in them, for box_persist_run.sh.
'use strict'
const { api } = require('./box_api.cjs')
const { startBot, plainNbt } = require('./box_wire763.cjs')
const { bookAfter, watchBook } = require('./recipes/book_watch.cjs')

// Above the player's head: free in any terrain. A click on air puts the block right there, as in vanilla.
const CHEST = [2, 3, 0]
const STAND = [-2, 3, 0]
const SIGN_BASE = [0, 3, 2]
const SIGN_TYPE = 7
const BREW_STARTED_TICKS = 100
const tool = { damage: 7, enchantments: [['efficiency', 3], ['unbreaking', 2]] }

// Chest window: 0..26 chest, 27..53 main, 54..62 hotbar.
async function fill(a) {
  await a.give(9, 'diamond_pickaxe', 1, tool)
  await a.give(10, 'oak_planks', 33)
  await a.give(11, 'iron_axe', 1, tool)
  await a.give(12, 'cobblestone', 12)
  await a.give(36, 'chest', 1)
  await a.hold(36)
  // Top face of an air block: the chest lands in the clicked cell itself; the second click opens it.
  await a.use(...CHEST)
  await a.use(...CHEST)
  await a.sync()
  await a.shift(27)
  await a.shift(28)
  await a.sync()
}

// A running brew: what of it survives the restart.
async function stations(a, bot, phase) {
  if (phase === 'write') {
    await a.give(37, 'brewing_stand', 1)
    await a.hold(37)
    await a.use(...STAND)
    await a.give(37, null)
    await a.give(13, 'potion', 1, { potion: 'water' })
    await a.give(14, 'nether_wart', 1)
    await a.give(15, 'blaze_powder', 1)
  }
  await a.use(...STAND)
  await a.sync()
  if (phase === 'write') for (const slot of [13, 14, 15]) await a.shift(5 + slot - 9)
  await a.ticks(BREW_STARTED_TICKS)
  await a.sync()
  const brew = { brewing: bot.w.props[0] > 0, fuel: bot.w.props[1] }
  await a.close()
  return { brew }
}

// A written sign: read back from the update packet while writing, from the chunk after the restart.
async function sign(a, bot, phase, chunkSigns) {
  if (phase !== 'write') return chunkSigns.join(' ')
  const [x, y, z] = SIGN_BASE
  await a.give(38, 'stone', 1)
  await a.hold(38)
  await a.use(x, y, z)
  await a.give(38, 'oak_sign', 1)
  let shown = ''
  bot.c.on('tile_entity_data', (d) => { shown = plainNbt(d.nbtData) })
  await a.use(x, y, z)
  const location = { x: bot.base.x + x, y: bot.base.y + y + 1, z: bot.base.z + z }
  bot.c.write('update_sign', { location, isFrontText: true, text1: 'kept', text2: '', text3: '', text4: 'after restart' })
  await a.ticks(5)
  await a.give(38, null)
  return shown
}

// The recipe book: what was unlocked, one recipe marked as seen and the crafting book left open.
async function recipeBook(a, bot, phase, book) {
  if (phase !== 'write') return bookAfter(book)
  await a.ticks(5)
  const known = [...book.added].sort()
  bot.c.write('recipe_book', { bookId: 0, bookOpen: true, filterActive: false })
  bot.c.write('displayed_recipe', { recipeId: known[0] })
  await a.ticks(5)
  return { known, fresh: known.slice(1), craftingOpen: true }
}

async function main() {
  const phase = process.argv[4]
  const chunkSigns = []
  let book
  const listen = (c) => {
    book = watchBook(c)
    c.on('map_chunk', (d) => {
      for (const e of d.blockEntities) if (e.type === SIGN_TYPE && e.nbtData) chunkSigns.push(plainNbt(e.nbtData))
    })
  }
  const bot = await startBot('KeepBot', listen)
  const a = api(bot)
  if (phase === 'write') await fill(a)
  else {
    await a.use(...CHEST)
    await a.sync()
  }
  const chest = { window: a.window(), block: a.block(...CHEST), ...a.contents() }
  await a.close()
  const out = { ...chest, ...(await stations(a, bot, phase)), sign: await sign(a, bot, phase, chunkSigns), book: await recipeBook(a, bot, phase, book), errors: bot.w.errors }
  console.log(JSON.stringify(out))
  process.exit(0)
}

main().catch((e) => { console.error(e); process.exit(1) })
