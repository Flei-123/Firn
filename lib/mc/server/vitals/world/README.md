# vitals/world

The world around the players: `weather.fi` (cycle and packets; timers in `weather_state.fi`), `daylight.fi` (day or night, the time packet),
`sleep.fi` (beds and skipping the night), `lightning.fi` (storm strikes, bolt entity kind 7), `game_event.fi` (the shared state change packet).
All are driven by `../vitals_phase.fi`; `/weather` and `/summon` call into them.

Tests: `tools/mc/server/vitals_run.sh world`.
