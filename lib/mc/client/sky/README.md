# lib/mc/client/sky

Client sky parts that need the user's pictures. `end_sky.draw` is called by `cl_frame*.fi` after `begin`;
`end_cube` is its pure geometry. The gradient sky of the overworld stays in `lib/mc/mc_sky.fi`.
Test: `tests/8062_mc_end_sky_cube.fi`.
