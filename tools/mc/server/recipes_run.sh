#!/usr/bin/env bash
# tools/mc/server/recipes_run.sh -- recipe list, unlocking and recipe placing of the Firn server against vanilla 1.20.1.
# Env: BOX_ONLY=recipeList,unlockByItems,unlockByWater,placeInInventory,placeInTable,placeInFurnace  BOX_KEEP=<dir>
exec env BOX_PROTOCOL=763 BOX_BOT=bot_recipes.cjs bash "$(dirname "$0")/box_run.sh"
