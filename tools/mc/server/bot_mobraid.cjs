'use strict'
// Raids: bad omen from a captain, the bar, the waves, the captain's banner, victory. `node bot_mobraid.cjs host port [scenario]`.
const { run } = require('./mob_kit.cjs')
const { reset } = require('./mob_watch.cjs')

const { EFFECT_BAD_OMEN, EFFECT_HERO, RAIDERS, listen, living, raiders, village } = require('./raid_kit.cjs')

const OMEN_AT = 400
const text = (value) => ({ type: 'string', value })
const int = (value) => ({ type: 'int', value })
const compound = (value) => ({ type: 'compound', value })
const LAYERS = [['mr', 9], ['bs', 8], ['cs', 7], ['bo', 8], ['ms', 15], ['hh', 8], ['mc', 8], ['bo', 15]]
// Raid.getLeaderBannerInstance.
const OMINOUS = {
  type: 'compound',
  name: '',
  value: {
    BlockEntityTag: compound({
      id: text('minecraft:banner'),
      Patterns: { type: 'list', value: { type: 'compound', value: LAYERS.map(([p, c]) => ({ Color: int(c), Pattern: text(p) })) } },
    }),
    HideFlags: int(32),
    display: compound({ Name: text('{"color":"gold","translate":"block.minecraft.ominous_banner"}') }),
  },
}

// Walks up to it and strikes until it is gone; with strength one blow does.
async function slay(bot, e) {
  await bot.cmd('effect give MobBot minecraft:strength 30 100', 100)
  for (let i = 0; i < 8 && !bot.dead(e); i++) {
    await bot.cmd(`tp MobBot ${(e.x - 1.5).toFixed(1)} ${e.y.toFixed(1)} ${e.z.toFixed(1)}`, 300)
    await bot.stand(e.x - 1.5, e.y, e.z, -90)
    bot.attack(e)
    await bot.ticks(13)
  }
  return bot.dead(e)
}

async function captain(bot, got) {
  const g = bot.state.ground
  const known = new Set(bot.of('pillager').map((e) => e.id))
  await bot.cmd(`summon minecraft:pillager 4.5 ${g} 0.5 {PatrolLeader:1b}`, 300)
  const e = await bot.until(() => bot.of('pillager').find((p) => !known.has(p.id)), 60)
  // Vanilla wants the exact banner, which is too long for a command: it is taken over from the bot's hand.
  bot.client.write('set_creative_slot', { slot: 36, item: { present: true, itemId: bot.data.itemsByName.white_banner.id, itemCount: 1, nbtData: OMINOUS } })
  bot.client.write('held_item_slot', { slotId: 0 })
  await bot.ticks(5)
  await bot.cmd('item replace entity @e[type=minecraft:pillager,limit=1] armor.head from entity MobBot weapon.mainhand', 300)
  await bot.hold(null)
  const seen = got.effects.length
  const slain = await slay(bot, e)
  const omen = await bot.until(() => got.effects.slice(seen).includes(EFFECT_BAD_OMEN), 40)
  return { slain, givesBadOmen: !!omen }
}

async function wave(bot, got, number) {
  const came = await bot.until(() => living(bot, 'pillager').length >= 3, 700)
  await bot.ticks(40)
  const group = raiders(bot)
  const facts = {
    came: !!came,
    pillagers: living(bot, 'pillager').length >= 3,
    vindicators: living(bot, 'vindicator').length >= 1,
    ravager: living(bot, 'ravager').length === 1,
    captain: group.some((e) => got.heads.get(e.id) === 'white_banner'),
  }
  // on easy vanilla rolls for the vindicators of the first and third wave
  if (number !== 2) delete facts.vindicators
  const victim = living(bot, 'pillager')[0]
  if (victim) facts.playerKill = await slay(bot, victim)
  await bot.cmd('tp MobBot 0.5 ' + bot.state.ground + ' 0.5', 300)
  for (const species of RAIDERS) await bot.cmd(`kill @e[type=minecraft:${species}]`, 200)
  await bot.ticks(60)
  return facts
}

async function raid(bot, got) {
  await village(bot)
  await bot.cmd('effect give MobBot minecraft:bad_omen 1000 0', 400)
  const started = await bot.until(() => got.titles.some((t) => t.includes('event.minecraft.raid')), 100)
  const early = await bot.until(() => living(bot, 'pillager').length > 0, 150)
  const facts = { barShown: !!started, waitsBeforeFirstWave: !early }
  for (const number of [1, 2, 3]) {
    for (const [name, value] of Object.entries(await wave(bot, got, number))) facts[`wave${number}_${name}`] = value
  }
  const won = await bot.until(() => got.titles.some((t) => t.includes('victory')), 400)
  facts.victory = !!won
  facts.hero = !!(await bot.until(() => got.effects.includes(EFFECT_HERO), 100))
  return facts
}

// A raid from the strongest omen: its first wave carries enchanted weapons. Far off, where no earlier raid still celebrates.
async function omen(bot, got) {
  await bot.goto(OMEN_AT, 0)
  await village(bot, bot.state.ground, OMEN_AT)
  await bot.cmd('effect give MobBot minecraft:bad_omen 1000 4', 400)
  const came = !!(await bot.until(() => living(bot, 'pillager').length >= 3, 700))
  await bot.ticks(40)
  const carried = new Set(living(bot, 'pillager').flatMap((e) => got.hands.get(e.id) || []))
  const facts = { came, multishot: carried.has('multishot') }
  for (const species of RAIDERS) await bot.cmd(`kill @e[type=minecraft:${species}]`, 200)
  return facts
}

const SCENARIOS = { captain, raid, omen }

run(async (bot, facts) => {
  const only = process.argv[4]
  const got = listen(bot)
  await bot.cmd('difficulty easy')
  await bot.cmd('gamerule doMobSpawning false')
  await bot.cmd('gamerule doDaylightCycle false')
  await bot.cmd('gamerule doWeatherCycle false')
  await bot.cmd('gamerule doPatrolSpawning false')
  for (const [name, scenario] of Object.entries(SCENARIOS)) {
    if (only && name !== only) continue
    await reset(bot)
    await bot.cmd('effect clear MobBot')
    facts[name] = await scenario(bot, got)
  }
  await reset(bot)
}, 900000)
