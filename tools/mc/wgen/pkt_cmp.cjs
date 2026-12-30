'use strict'
const fs = require('fs')
const [vf, ff] = process.argv.slice(2)
const IGNORE = new Set((process.env.ORDER_IGNORE || 'update_time,time,entity_metadata,entity_velocity,entity_teleport,rel_entity_move,entity_move_look,entity_look,entity_head_rotation,entity_update_attributes,update_attributes,entity_equipment,player_info,player_remove,named_entity_spawn,spawn_entity,entity_destroy,declare_recipes,tags,declare_commands,advancements,recipe_book_settings,recipe_book_add,recipe_book_remove,server_data,feature_flags,custom_payload,sync_entity_position,unlock_recipes,sound_effect,named_sound_effect,block_change,multi_block_change,acknowledge_player_digging,block_break_animation,world_particles,statistics,update_light,tile_entity_data,map_chunk,chunk_biomes,unload_chunk,system_chat,chunk_batch_start,chunk_batch_finished,boss_bar,bundle_delimiter,experience,set_ticking_state,step_tick,post_effects,set_time,level_chunk_with_light,light_update,forget_level_chunk').split(','))
function norm(packets, loose, ambient) {
  const res = []
  let statuses = 0
  let prev = ''
  for (let p of packets) {
    const prevName = prev
    prev = p.split(' ')[0]
    if (prev === 'set_slot' && prevName === 'recipe_book_add') continue
    if (loose) p = p.replace(/^(position|update_view_position) .*/, '$1')
    const name = p.split(' ')[0]
    if (IGNORE.has(name) || (ambient && name === 'world_event')) continue
    if (ambient && name === 'entity_status' && ++statuses > 1) continue
    res.push(p.replace(/"entityId":\d+/, '"entityId":0').replace(/^spawn_position .*/, 'spawn_position'))
  }
  const merged = []
  for (const p of res) {
    const name = p.split(' ')[0]
    const last = merged[merged.length - 1]
    if (last && last.name === name && (name === 'set_slot' || name === 'window_items')) { last.n++; continue }
    merged.push({ name, text: p, n: 1 })
  }
  return merged.map((m) => (m.name === 'set_slot' || m.name === 'window_items' ? 'inventory' : m.text))
}
// Vanilla finishes the movement packet that carried the player through an end portal with the old coordinates before
// the pending teleport puts him back: the view centre leaves and returns (A, B, A). Firn has no reason to copy that.
function dropViewBounce(packets) {
  const views = []
  packets.forEach((p, i) => { if (p.startsWith('update_view_position')) views.push(i) })
  const drop = new Set()
  for (let k = 0; k + 2 < views.length; k++) {
    const [a, b, c] = [views[k], views[k + 1], views[k + 2]]
    if (packets[a] !== packets[c] || packets[a] === packets[b]) continue
    drop.add(b)
    drop.add(c)
    k += 2
  }
  return packets.filter((_, i) => !drop.has(i))
}
// Vanilla checks a move sent before its next tick against the position from before a teleport, rejects it
// ("moved too quickly") and repeats the same position packet; whether that happens depends on timing.
// Applied to the vanilla stream only, so a doubled position from Firn still fails.
function dropRejectedMoveRepeats(packets) {
  const seen = new Set()
  return packets.filter((p) => {
    if (!p.startsWith('position ')) return true
    if (seen.has(p)) return false
    seen.add(p)
    return true
  })
}
function chunkRuns(packets) {
  const names = packets.map((p) => p.split(' ')[0])
  return names.filter((n) => n === 'map_chunk').length
}
const v = JSON.parse(fs.readFileSync(vf, 'utf8'))
const f = JSON.parse(fs.readFileSync(ff, 'utf8'))
let bad = 0
if (v.errors.length || f.errors.length) { console.log('errors', JSON.stringify(v.errors), JSON.stringify(f.errors)); bad++ }
const n = Math.max(v.marks.length, f.marks.length)
for (let i = 0; i < n; i++) {
  const vm = v.marks[i], fm = f.marks[i]
  if (vm && !/^(join|execute in|raw:enter|raw:leave|raw:end)/.test(vm.cmd)) continue
  if (!vm || !fm) { console.log('mark count differs'); bad++; break }
  // join and respawn end at the world spawn, which Firn does not search like vanilla: order only, no coordinates
  const loose = (vm.cmd.startsWith('raw:') && !vm.cmd.startsWith('raw:end')) || vm.cmd === 'join' || vm.cmd === 'raw:endrespawn'
  const ambient = vm.cmd === 'join'
  const clean = (packets) => (vm.cmd.startsWith('raw:end') ? dropViewBounce(norm(packets, loose, ambient)) : norm(packets, loose, ambient))
  const a = clean(dropRejectedMoveRepeats(vm.packets)), b = clean(fm.packets)
  const same = JSON.stringify(a) === JSON.stringify(b)
  console.log(`${same ? '  ok   ' : '  DIFF '} ${vm.cmd}  (vanilla ${a.length}, firn ${b.length}, chunks ${chunkRuns(vm.packets)}/${chunkRuns(fm.packets)})`)
  if (!same || process.env.ORDER_VERBOSE) {
    const max = Math.max(a.length, b.length)
    for (let k = 0; k < max; k++) {
      const x = a[k] === undefined ? '-' : a[k], y = b[k] === undefined ? '-' : b[k]
      console.log(`    ${x === y ? '=' : '!'} ${x.slice(0, 150)}${x === y ? '' : '   |   ' + y.slice(0, 150)}`)
    }
  }
  if (!same) bad++
}
process.exit(bad ? 1 : 0)
