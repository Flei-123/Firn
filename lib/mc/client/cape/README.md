# lib/mc/client/cape — capes

The cape from a profile's `textures` property, swinging like vanilla's `CapeLayer`.
- `swing.fi`: the trailing point, bob and walk cycle per tick, and the three angles.
- `shape.fi`: the cloak box in the figure's model space.
- `feature.fi`: draws it on the `LIMB_CLOAK` anchors of the player figures.

Gates: `tools/mc/capes/run_cape_math.sh` (against vanilla's classes), `tools/mc/play/run_capes.sh` (on screen).
