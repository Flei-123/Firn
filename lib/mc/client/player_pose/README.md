# player_pose
What a player's pose adds to the figure (others, and the own one in third person): bed direction for sleeping, elytra wings, riptide swirls.
Entry point: `feature.install` (cl_features). The lying / prone body is `mc.mc_player_draw`.
Gates: `tools/mc/play/run_player_poses.sh` (a second client puts a player into these poses), `run_self_pose.sh` (own figure).
