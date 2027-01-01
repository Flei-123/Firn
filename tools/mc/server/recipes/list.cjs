// SPDX-License-Identifier: MPL-2.0
// Update Recipes and the first recipe book packet: every recipe by content, grouped by its type.
'use strict'
const crypto = require('crypto')

// Key order and packet order carry no meaning; item order inside an ingredient does not either.
function canonical(v, key) {
  if (Array.isArray(v)) {
    const items = v.map((x) => canonical(x))
    const choice = v.length && v[0] && typeof v[0] === 'object' && 'present' in v[0]
    return choice ? items.sort((x, y) => JSON.stringify(x).localeCompare(JSON.stringify(y))) : items
  }
  if (v && typeof v === 'object') return Object.fromEntries(Object.keys(v).sort().map((k) => [k, canonical(v[k], k)]))
  return v
}

async function recipeList(a, bot, out) {
  const lines = {}
  for (const r of bot.book.list) {
    const type = r.type.replace('minecraft:', '')
    const line = `${r.recipeId} ${JSON.stringify(canonical(r.data))}`
    lines[type] = lines[type] || []
    lines[type].push(line)
  }
  for (const type of Object.keys(lines).sort()) {
    const sorted = lines[type].sort()
    out[`list ${type}`] = `${sorted.length} ${crypto.createHash('sha1').update(sorted.join('\n')).digest('hex')}`
    // one readable sample, so a difference says what is wrong
    out[`sample ${type}`] = sorted[0]
  }
  const init = bot.book.init
  out.joinBook = init && JSON.stringify([init.craftingBookOpen, init.filteringCraftable, init.smeltingBookOpen, init.filteringSmeltable, init.recipes1, init.recipes2])
}

module.exports = { recipeList }
