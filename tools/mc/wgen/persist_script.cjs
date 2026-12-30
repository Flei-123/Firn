'use strict'
// The edit and check steps both persist bots run. All of it happens inside a stone room built first: beside a lake
// the holes would fill with water, and over a cave there would be no floor to place on.
const FINAL_OFFSET = { x: -2.25, z: 1.5 }
const FACE_UP = 1

const cellOf = (pos) => ({ x: Math.floor(pos.x), y: Math.floor(pos.y), z: Math.floor(pos.z) })

function roomCommands({ x, y, z }) {
  return [
    `fill ${x - 4} ${y - 4} ${z - 3} ${x + 5} ${y + 4} ${z + 3} minecraft:stone`,
    `fill ${x - 3} ${y} ${z - 2} ${x + 4} ${y + 3} ${z + 2} minecraft:air`,
  ]
}

// drive: command, giveStone, holdFirstSlot, dig, place, move, block (reads a cell); air and stone are its block values
async function runEdit({ out, clock, drive }) {
  await clock.seconds(3)
  const { x, y, z } = cellOf(out.pos)
  for (const command of roomCommands({ x, y, z })) drive.command(command)
  await clock.seconds(2)
  drive.giveStone()
  for (const dy of [-1, -2]) {
    drive.dig(x + 2, y + dy, z)
    await clock.seconds(1)
  }
  drive.holdFirstSlot()
  drive.place(x + 3, y - 1, z, FACE_UP)
  await clock.seconds(1)
  out.final_pos = { x: out.pos.x + FINAL_OFFSET.x, y: out.pos.y, z: out.pos.z + FINAL_OFFSET.z }
  drive.move(out.final_pos)
  await clock.seconds(1)
  out.expect = [
    { x: x + 2, y: y - 1, z, block: drive.air },
    { x: x + 2, y: y - 2, z, block: drive.air },
    { x: x + 3, y, z, block: drive.stone },
  ]
  out.after = out.expect.map((e) => drive.block(e.x, e.y, e.z))
}

// state: what runEdit left behind
async function runCheck({ out, state, clock, drive }) {
  await clock.seconds(3)
  out.state = state
  out.after = state.expect.map((e) => drive.block(e.x, e.y, e.z))
  const { x, y, z } = cellOf(state.pos)
  drive.move(state.pos)
  drive.holdFirstSlot()
  await clock.seconds(1)
  drive.place(x + 2, y - 3, z, FACE_UP)
  await clock.seconds(2)
  out.placed = drive.block(x + 2, y - 2, z)
}

module.exports = { runEdit, runCheck }
