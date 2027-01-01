// SPDX-License-Identifier: MPL-2.0
// Collects the recipe packets a client gets, from login on.
'use strict'

function watchBook(c) {
  const book = { list: [], init: null, added: new Set(), ghosts: [] }
  c.on('declare_recipes', (d) => { book.list = d.recipes })
  c.on('unlock_recipes', (d) => {
    if (d.action === 0) book.init = d
    if (d.action === 1) for (const id of d.recipes1) book.added.add(id)
  })
  c.on('craft_recipe_response', (d) => book.ghosts.push(`${d.windowId} ${d.recipe}`))
  return book
}

// The ids unlocked since the last call, sorted.
function takeAdded(book) {
  const ids = [...book.added].sort()
  book.added.clear()
  return ids.map((id) => id.replace('minecraft:', '')).join(' ')
}

// The book as the join packet describes it.
function bookAfter(book) {
  const init = book.init || { recipes1: [], recipes2: [] }
  return { known: [...init.recipes1].sort(), fresh: [...init.recipes2].sort(), craftingOpen: !!init.craftingBookOpen }
}

module.exports = { watchBook, takeAdded, bookAfter }
