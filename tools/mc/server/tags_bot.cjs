'use strict'
// Common entity tags of /summon (gravity, sound, name, AI, tags, passengers); prints one fact line each.
// tags_run.sh compares vanilla and Firn. usage: tags_bot.cjs <host> <port>
const kit = require('./object_kit.cjs')

const [host, port] = process.argv.slice(2)
const w = kit.open(host, port)
const { k, Y, watcher, command, clear, say } = w

// Entity metadata indices of protocol 763; mob flags carry NoAI in bit 0.
const META = { name: 2, visible: 3, silent: 4, noGravity: 5, mobFlags: 15 }

const all = (type) => k.of(watcher, type)
const spawned = async (type, count = 1) => {
  await k.until(() => all(type).length >= count, 3000)
  await k.sleep(300)
  return all(type)[0]
}
const round = (v) => Math.round(v * 10) / 10
const at = (e) => e ? `${round(e.x)},${round(e.y)},${round(e.z)}` : 'none'
const meta = (e, key) => e && e.meta[key] !== undefined ? JSON.stringify(e.meta[key]) : 'unset'

async function floating () {
  for (const [type, nbt] of [['pig', '{NoGravity:1b}'], ['armor_stand', '{NoGravity:1b}'], ['tnt', '{NoGravity:1b,Fuse:600}'], ['boat', '{NoGravity:1b}'], ['minecart', '{NoGravity:1b}']]) {
    await clear()
    await command(`/summon ${type} 4.5 ${Y + 3} 6.5 ${nbt}`)
    const e = await spawned(type)
    await k.sleep(1500)
    // Primed TNT keeps the small hop of its priming, which nothing damps to zero; only "still up" matters.
    say('float_' + type, { up: !!e && e.y > Y + 2.5, flag: meta(e, META.noGravity) })
  }
}

async function named () {
  await clear()
  await command(`/summon pig 4.5 ${Y} 6.5 {NoAI:1b,Silent:1b,CustomName:'"Bob"',CustomNameVisible:1b}`)
  const e = await spawned('pig')
  say('named', { name: meta(e, META.name), visible: meta(e, META.visible), silent: meta(e, META.silent) })
}

async function still () {
  await clear()
  await command(`/summon pig 4.5 ${Y + 2} 6.5 {NoAI:1b}`)
  const e = await spawned('pig')
  await k.sleep(3000)
  say('noai', { at: at(e), flags: meta(e, META.mobFlags) })
}

const pigAt = (x, extra = '') => command(`/summon pig ${x} ${Y} 6.5 {NoAI:1b${extra}}`)
const left = () => all('pig').map((e) => round(e.x)).sort((a, b) => a - b).join(',') || 'none'

async function selected () {
  for (const [label, selector] of [['tag_a', '@e[tag=a]'], ['tag_b', '@e[tag=b]'], ['tag_none', '@e[type=pig,tag=]'], ['not_tag', '@e[type=pig,tag=!a]'], ['name', '@e[name=Bob]']]) {
    await clear()
    await pigAt(2.5, ',Tags:["a"]')
    await pigAt(4.5, ',Tags:["a","b"]')
    await pigAt(6.5)
    await pigAt(8.5, ",CustomName:'\"Bob\"'")
    await spawned('pig', 4)
    await command(`/kill ${selector}`, 2000)
    say(label, { left: left() })
  }
}

// Vehicle and rider types along the passenger lists, from the bottom up.
const riders = (e) => {
  const ids = watcher.passengers.get(e.eid) || []
  return ids.map((id) => { const r = watcher.entities.get(id); return r ? r.type + (riders(r) ? '(' + riders(r) + ')' : '') : '?' }).join(',')
}

async function mounted () {
  const cases = [
    ['minecart', '{Passengers:[{id:"minecraft:pig"}]}'],
    ['boat', '{Passengers:[{id:"minecraft:pig"},{id:"minecraft:cow"}]}'],
    ['pig', '{NoAI:1b,Passengers:[{id:"minecraft:zombie",Passengers:[{id:"minecraft:chicken"}]}]}']
  ]
  for (const [type, nbt] of cases) {
    await clear()
    await command(`/summon ${type} 4.5 ${Y} 6.5 ${nbt}`)
    const e = await spawned(type)
    await k.sleep(700)
    say('ride_' + type, { riders: (e && riders(e)) || 'none' })
  }
}

async function main () {
  await w.ready()
  await command('/difficulty easy')
  await floating()
  await named()
  await still()
  await selected()
  await mounted()
  w.close()
}

main().catch((err) => { console.log('crash ' + err.stack); process.exit(1) })
