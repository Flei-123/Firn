'use strict'
// Waiting in SERVER seconds. A server sends update_time every 20 ticks, so counting those packets tells
// how many ticks it really ran. A fixed wall-clock sleep does not: on a loaded machine the vanilla server
// runs a few ticks per second and a bot that sleeps moves on before its last command has had an effect.
const STALL_MS = 180000

class ServerClock {
  constructor() {
    this.beats = 0
    this.waiting = []
  }

  // Call once per update_time packet.
  beat() {
    this.beats++
    const due = this.waiting.filter((w) => w.at <= this.beats)
    this.waiting = this.waiting.filter((w) => w.at > this.beats)
    for (const w of due) { clearTimeout(w.timer); w.resolve() }
  }

  // The first beat may come right after the call, so n full seconds need n + 1 beats.
  seconds(n) {
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error(`server clock stalled: ${n} s did not pass in ${STALL_MS} ms`)), STALL_MS)
      this.waiting.push({ at: this.beats + n + 1, resolve, timer })
    })
  }
}

module.exports = { ServerClock }
