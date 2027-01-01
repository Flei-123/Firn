# view_effects
Screen effects of the own player's status effects: nausea warps the camera, darkness pulls in a black fog.
Entry points: `feature.install` (cl_features), `feature.apply_camera` (cl_loop), `feature.darken` (cl_frame.view_fog).
Gate: `tools/mc/play/run_view_effects.sh`.
