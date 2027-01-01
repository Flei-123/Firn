# player_pose
What another player's pose adds to his model: bed direction for sleeping, elytra wings, riptide swirls.
Entry point: `feature.install` (cl_features). The lying / prone body is `mc.mc_player_draw`.
Gate: `tools/mc/play/run_player_poses.sh` (a second client puts a player into these poses).
