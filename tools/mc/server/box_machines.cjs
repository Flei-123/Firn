// SPDX-License-Identifier: MPL-2.0
// Hopper, dropper and dispenser cases of the container gate: every `out[name]` is compared between vanilla and Firn.
'use strict'

// Inventory slots this file fills; in a window with n container slots, inventory slot k sits at n + k - 9.
const COBBLE = 27
const BUCKET = 28
const HOPPER_SIZE = 5
const DISPENSER_SIZE = 9
const CHEST_SIZE = 27
const MOVE_TICKS = 80
const PULSE_TICKS = 12

const at = (x, y, z) => `~${x} ~${y} ~${z}`

async function open(a, x, y, z) {
  await a.use(x, y, z)
  await a.sync()
}

async function look(a, x, y, z) {
  await open(a, x, y, z)
  const seen = a.contents().slots
  await a.close()
  return seen
}

async function fill(a, x, y, z, size, slot) {
  await open(a, x, y, z)
  await a.shift(size + slot - 9)
  await a.sync()
  await a.close()
}

async function pulse(a, x, y, z) {
  await a.command(`setblock ${at(x, y, z)} redstone_block`)
  await a.ticks(PULSE_TICKS)
  await a.command(`setblock ${at(x, y, z)} air`)
  await a.ticks(PULSE_TICKS)
}

// A powered hopper keeps its items; once released they all end up in the chest below.
async function lockedHopper(a, out) {
  await a.command(`setblock ${at(-3, 0, -3)} chest`)
  await a.command(`setblock ${at(-3, 1, -3)} hopper`)
  await a.command(`setblock ${at(-4, 1, -3)} redstone_block`)
  await a.give(COBBLE, 'cobblestone', 5)
  await fill(a, -3, 1, -3, HOPPER_SIZE, COBBLE)
  await a.ticks(MOVE_TICKS)
  out.hopper_locked = await look(a, -3, 1, -3)
  await a.command(`setblock ${at(-4, 1, -3)} air`)
  await a.ticks(MOVE_TICKS)
  out.hopper_released = await look(a, -3, 1, -3)
  out.hopper_chest = await look(a, -3, 0, -3)
}

// A hopper nobody ever opens pulls out of the chest above into the chest below.
async function hopperChain(a, out) {
  await a.command(`setblock ${at(3, 0, -3)} chest`)
  await a.command(`setblock ${at(3, 2, -3)} chest`)
  await a.give(COBBLE, 'cobblestone', 4)
  await fill(a, 3, 2, -3, CHEST_SIZE, COBBLE)
  await a.command(`setblock ${at(3, 1, -3)} hopper`)
  await a.ticks(MOVE_TICKS)
  out.chain_top = await look(a, 3, 2, -3)
  out.chain_bottom = await look(a, 3, 0, -3)
}

// One item per rising edge, straight into the container it faces.
async function dropper(a, out) {
  await a.command(`setblock ${at(-3, 0, 4)} chest`)
  await a.command(`setblock ${at(-3, 0, 3)} dropper[facing=south]`)
  await a.give(COBBLE, 'cobblestone', 7)
  await fill(a, -3, 0, 3, DISPENSER_SIZE, COBBLE)
  for (let i = 0; i < 3; i++) await pulse(a, -4, 0, 3)
  out.dropper_rest = await look(a, -3, 0, 3)
  out.dropper_chest = await look(a, -3, 0, 4)
  // A dropper is a full block: the chest under it stays shut.
  await a.command(`setblock ${at(-3, 1, 4)} dropper`)
  await a.use(-3, 0, 4)
  out.chest_under_dropper = a.window()
}

// A dispenser pours its water bucket and takes the water back with the empty one.
async function dispenser(a, out) {
  await a.command(`setblock ${at(-3, 2, 0)} dispenser[facing=west]`)
  await a.give(BUCKET, 'water_bucket', 1)
  await fill(a, -3, 2, 0, DISPENSER_SIZE, BUCKET)
  await pulse(a, -2, 2, 0)
  out.dispenser_poured = a.block(-4, 2, 0)
  out.dispenser_empty = await look(a, -3, 2, 0)
  await pulse(a, -2, 2, 0)
  out.dispenser_taken = a.block(-4, 2, 0)
  out.dispenser_full = await look(a, -3, 2, 0)
}

async function machines(a, out) {
  await lockedHopper(a, out)
  await hopperChain(a, out)
  await dropper(a, out)
  await dispenser(a, out)
}

module.exports = { machines }
