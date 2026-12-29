'use strict'
// A dimension change is complete when the position that follows the respawn has arrived. How long that takes depends
// on chunk loading, so a fixed number of server seconds cuts the packet stream off on a loaded machine.
const ARRIVE_LIMIT_S = 120

class Arrivals {
  constructor(clock) {
    this.clock = clock
    this.count = 0
    this.respawned = false
  }

  // Call once per respawn packet.
  respawn() { this.respawned = true }

  // Call once per position packet.
  position() {
    if (!this.respawned) return
    this.respawned = false
    this.count++
  }

  // Runs the action that leads into another dimension and waits until the player is there, plus one server second.
  async after(action) {
    const before = this.count
    action()
    for (let s = 0; this.count === before; s++) {
      if (s === ARRIVE_LIMIT_S) throw new Error(`no arrival within ${ARRIVE_LIMIT_S} server seconds`)
      await this.clock.seconds(1)
    }
    await this.clock.seconds(1)
  }
}

module.exports = { Arrivals }
