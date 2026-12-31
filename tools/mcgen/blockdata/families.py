# SPDX-License-Identifier: MPL-2.0
"""Which game classes make a behaviour family and which block tags the server asks for.

A block belongs to the first class of its hierarchy (most derived first) that is listed in BLOCK_CLASSES, so a subclass only
needs an entry when it behaves differently from its base. The list order is the family id: only append."""

BLOCK_CLASSES = """
AirBlock AnvilBlock AttachedStemBlock AzaleaBlock BambooSaplingBlock BambooStalkBlock BannerBlock WallBannerBlock BarrelBlock
BaseCoralPlantTypeBlock BaseCoralWallFanBlock CoralPlantBlock CoralFanBlock CoralWallFanBlock CoralBlock BeehiveBlock
BeetrootBlock BellBlock BigDripleafBlock BigDripleafStemBlock AbstractFurnaceBlock BrewingStandBlock BubbleColumnBlock
BuddingAmethystBlock AmethystClusterBlock ButtonBlock LeverBlock GrindstoneBlock CactusBlock CakeBlock
CalibratedSculkSensorBlock SculkSensorBlock CampfireBlock CandleBlock CandleCakeBlock CarpetBlock CarrotBlock PotatoBlock
TorchflowerCropBlock CropBlock CarvedPumpkinBlock CauldronBlock LayeredCauldronBlock LavaCauldronBlock PowderSnowCauldronBlock
CaveVinesBlock CaveVinesPlantBlock KelpBlock KelpPlantBlock TwistingVinesBlock TwistingVinesPlantBlock WeepingVinesBlock
WeepingVinesPlantBlock CeilingHangingSignBlock WallHangingSignBlock StandingSignBlock WallSignBlock ChainBlock ChestBlock
TrappedChestBlock EnderChestBlock ChiseledBookShelfBlock ChorusFlowerBlock ChorusPlantBlock CocoaBlock CommandBlock
ComparatorBlock RepeaterBlock ComposterBlock ConcretePowderBlock ConduitBlock DaylightDetectorBlock DeadBushBlock
DecoratedPotBlock DetectorRailBlock PoweredRailBlock RailBlock DirtPathBlock DispenserBlock DropperBlock DragonEggBlock
EndPortalFrameBlock EndRodBlock FarmBlock FenceBlock FenceGateBlock FireBlock SoulFireBlock FlowerBlock FlowerPotBlock
FrogspawnBlock FrostedIceBlock IceBlock FungusBlock GlazedTerracottaBlock SculkVeinBlock MultifaceBlock GrassBlock
MyceliumBlock NyliumBlock SnowyDirtBlock FallingBlock HangingRootsBlock HopperBlock HugeMushroomBlock JigsawBlock JukeboxBlock
LadderBlock LanternBlock LeavesBlock MangroveLeavesBlock LecternBlock LightningRodBlock LoomBlock MagmaBlock
MangrovePropaguleBlock SaplingBlock MangroveRootsBlock StemBlock MovingPistonBlock PistonBaseBlock PistonHeadBlock MushroomBlock
NetherPortalBlock NetherSproutsBlock NetherWartBlock NoteBlock ObserverBlock WallSkullBlock SkullBlock PinkPetalsBlock
PitcherCropBlock PointedDripstoneBlock PowderSnowBlock PoweredBlock PressurePlateBlock WeightedPressurePlateBlock
RedStoneOreBlock RedStoneWireBlock RedstoneLampBlock RedstoneTorchBlock RedstoneWallTorchBlock TorchBlock WallTorchBlock
RootsBlock ScaffoldingBlock SculkShriekerBlock SculkCatalystBlock SculkBlock SeaPickleBlock SeagrassBlock ShulkerBoxBlock
SlimeBlock HoneyBlock SmallDripleafBlock SnifferEggBlock SnowLayerBlock SporeBlossomBlock StonecutterBlock SugarCaneBlock
SweetBerryBushBlock TallFlowerBlock TallGrassBlock TallSeagrassBlock DoublePlantBlock TargetBlock TntBlock TrapDoorBlock
TripWireBlock TripWireHookBlock TurtleEggBlock VineBlock WaterlilyBlock WitherRoseBlock BushBlock StairBlock SlabBlock
WallBlock IronBarsBlock DoorBlock BedBlock RotatedPillarBlock InfestedRotatedPillarBlock BrushableBlock
""".split()

# How an item puts its block into the world; the first matching class of the item's hierarchy wins, plain otherwise.
ITEM_KINDS = ["PLAIN", "DOUBLE_HIGH", "BED", "WALL_DOWN", "WALL_UP", "SCAFFOLD", "ON_WATER", "GAME_MASTER", "HOE", "AXE", "SHOVEL", "BONE_MEAL"]
ITEM_CLASSES = {
    "DoubleHighBlockItem": "DOUBLE_HIGH",
    "BedItem": "BED",
    "HangingSignItem": "WALL_UP",
    "StandingAndWallBlockItem": "WALL_DOWN",
    "ScaffoldingBlockItem": "SCAFFOLD",
    "PlaceOnWaterBlockItem": "ON_WATER",
    "GameMasterBlockItem": "GAME_MASTER",
    "HoeItem": "HOE",
    "AxeItem": "AXE",
    "ShovelItem": "SHOVEL",
    "BoneMealItem": "BONE_MEAL",
}

# Two words of 28 bits each.
TAGS = """
dirt sand walls fences wooden_fences fence_gates wall_post_override snow_layer_cannot_survive_on snow_layer_can_survive_on
bamboo_plantable_on dead_bush_may_place_on nylium soul_fire_base_blocks infiniburn_overworld infiniburn_nether infiniburn_end
small_dripleaf_placeable big_dripleaf_placeable mushroom_grow_block jungle_logs wall_hanging_signs all_hanging_signs
wooden_buttons wooden_pressure_plates rails leaves logs unstable_bottom_center snow ice climbable shulker_boxes
replaceable_by_trees moss_replaceable azalea_grows_on crops beds doors trapdoors stairs slabs saplings flowers candle_cakes
cauldrons campfires maintains_farmland fire wall_signs standing_signs buttons small_flowers enderman_holdable anvil
""".split()

# What a tag of the list is called in newer versions.
TAG_RENAMES = {
    "snow_layer_cannot_survive_on": "cannot_support_snow_layer",
    "snow_layer_can_survive_on": "support_override_snow_layer",
    "bamboo_plantable_on": "supports_bamboo",
    "dead_bush_may_place_on": "supports_dry_vegetation",
    "small_dripleaf_placeable": "supports_small_dripleaf",
    "big_dripleaf_placeable": "supports_big_dripleaf",
    "mushroom_grow_block": "overrides_mushroom_light_requirement",
}


def family_name(class_name):
    stem = class_name[:-5] if class_name.endswith("Block") else class_name
    out = ""
    for i, c in enumerate(stem):
        if c.isupper() and i and not stem[i - 1].isupper():
            out += "_"
        out += c.upper()
    return out or "BLOCK"
