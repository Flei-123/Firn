// SPDX-License-Identifier: MPL-2.0
// What has dropped since a mark, by conservation: items on the ground plus items picked up. Stacks merge and get picked
// up at times that depend on server load; their sum does not.
'use strict'

const newDropState = () => ({ items: new Map(), picked: {}, mark: {} })

// The stack an item entity carries changed (spawn, merge, partial pickup).
const itemSeen = (w, id, name, n) => w.drops.items.set(id, { name, n })
const itemGone = (w, id) => w.drops.items.delete(id)

function itemPicked(w, id, count) {
  const stack = w.drops.items.get(id)
  if (!stack) return
  w.drops.picked[stack.name] = (w.drops.picked[stack.name] || 0) + count
  if (stack.n <= count) w.drops.items.delete(id)
  else stack.n -= count
}

function total(w) {
  const sum = { ...w.drops.picked }
  for (const s of w.drops.items.values()) sum[s.name] = (sum[s.name] || 0) + s.n
  return sum
}

const markDrops = (w) => { w.drops.mark = total(w) }

// { item: count } in name order.
function dropsSinceMark(w) {
  const now = total(w)
  const out = {}
  for (const name of Object.keys(now).sort()) {
    const n = now[name] - (w.drops.mark[name] || 0)
    if (n) out[name] = n
  }
  return out
}

module.exports = { newDropState, itemSeen, itemGone, itemPicked, markDrops, dropsSinceMark }
