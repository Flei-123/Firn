# tick
`tick_sched.fi`: scheduled ticks with the ordering of vanilla `LevelTicks` (due tick, priority, insertion; one pending tick per position and kind).
Used by `rs/rs_core.fi` twice: block ticks and fluid ticks. Test: `tests/6654_mc_tick_sched.fi`.
