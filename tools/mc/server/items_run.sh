#!/usr/bin/env bash
# tools/mc/server/items_run.sh -- potions, tipped arrows, dispenser behaviours and enchantments of the Firn server against vanilla 1.20.1.
# Env: BOX_ONLY=thrown,lingering,tipped,water,flint,boneMeal,bottle,egg,bow,fireAspect,mending,vanishing,cauldron,candleCake,hive,hiveDispenser,signs,hanging,writing,lectern,cloning,binding,soulSpeed,frostWalker,wash,spectral,thrownCloud,respiration  BOX_KEEP=<dir>
exec env BOX_PROTOCOL=763 BOX_ANIMALS=true BOX_BOT=bot_items.cjs bash "$(dirname "$0")/box_run.sh"
