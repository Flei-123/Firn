# block

Behaviour of every block that is neither redstone nor fluid. A block gets its behaviour from its vanilla class: the generator
(`tools/mcgen/blockdata`) writes the family of each block into `mc_bdata`, and each module here registers an `rs_core.Comp`
for the families it owns. Never test for block names to pick behaviour; use the family or a block tag (`mc_bfamily`).

`bk_bind.families_bind` binds all modules and is called from `sv_block_kinds.fi`. A block that redstone already bound by
name keeps that kind.

A kind answers: `place_state` (vanilla `getStateForPlacement`), `survives` (`canSurvive`), `replaceable`, `placed_by`,
`placed`, `removed`, `shape` (`updateShape`) and `tick`. The right click itself is `place/pl_run.fi`.

Losing the support: a kind with `watch` (which neighbours hold it, helpers in `rs/rs_watch.fi`) is broken by the engine
when such a neighbour changes and `survives` says no, with its drops; with `break_delay` it breaks on a later tick like
vanilla's scheduled ticks. Put new support rules there instead of into a `shape` hook.

| File | Blocks |
|---|---|
| `bk_query.fi` | the questions about neighbours all modules share |
| `bk_gravity.fi` | falling blocks, concrete powder (entity: `ent/ent_falling.fi`) |
| `bk_facing.fi` | blocks that only choose a direction |
| `bk_support.fi` | blocks that only need something to hold them, tilled ground |
| `bk_skylight.fi` | light of the sky at a block, without a light engine |
| `bk_wall_mounted.fi`, `bk_standing.fi` | torches, ladders, signs, banners, heads, lanterns, bells |
| `bk_stack.fi` | slabs, candles, snow layers and other blocks that stack in one cell |
| `bk_connect.fi`, `bk_wall.fi`, `bk_stairs.fi` | shapes that follow the neighbours; the rules live in `mc/blockrules`, shared with the world generator |
| `bk_door.fi`, `bk_tall.fi`, `bk_chest.fi` | two-part blocks |
| `bk_open.fi` | opening doors, trapdoors and gates, by hand or redstone |
| `random/`, `tool/`, `use/`, `piston/` | random ticks; tools and bone meal; cake and cauldrons; pistons |
| `bk_partner.fi` | the second half of doors, beds and tall plants: following and breaking together |
| `bk_plant.fi`, `bk_growth.fi`, `bk_vine.fi`, `bk_dripleaf.fi`, `bk_chorus.fi` | plants |
| `bk_coral.fi` | corals, including death out of water |
| `bk_terrain.fi` | snowy ground, leaves, mushroom caps, campfires, scaffolding |
| `bk_rail.fi` | rail shapes and curves |
| `bk_rail_power.fi`, `bk_rail_detector.fi` | powered and activator rail current, detector rail (carts report through `ent/vehicle/minecart`) |
| `bk_misc.fi` | dripstone, bamboo, note block, jigsaw |

Gates: `tools/mc/server/rs_run.sh place` (every block item against vanilla 1.20.1), `rs_run.sh support` (losing the
support; set `PLACE_PART=k/3`, one full run overflows the server's entity table), `rs_run.sh fluid` (gravity),
`BOX_BOT=bot_place_core.cjs box_run.sh` (a short core of placement and support, `BOX_PROTOCOL=763|777`).
| `bk_frosted_ice.fi` | frosted ice of the frost walker enchantment: scheduled melting |
