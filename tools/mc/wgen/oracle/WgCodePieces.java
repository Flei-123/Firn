package net.minecraft.world.level.levelgen;

import net.minecraft.world.level.levelgen.structure.templatesystem.StructurePlaceSettings;
import net.minecraft.world.level.levelgen.structure.templatesystem.StructureTemplate;
import net.minecraft.world.level.levelgen.structure.TemplateStructurePiece;
import net.minecraft.world.level.levelgen.structure.structures.EndCityPieces;
import net.minecraft.world.level.block.Blocks;
import java.lang.reflect.Field;
import java.util.List;
import net.minecraft.core.BlockPos;
import net.minecraft.core.registries.Registries;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.util.RandomSource;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.levelgen.structure.BoundingBox;
import net.minecraft.world.level.levelgen.structure.ScatteredFeaturePiece;
import net.minecraft.world.level.levelgen.structure.StructurePiece;
import net.minecraft.world.level.levelgen.structure.structures.DesertPyramidPiece;
import net.minecraft.world.level.levelgen.structure.structures.SwampHutPiece;

/**
 * The vanilla side of the code-built structures. Vanilla pieces remember their height from whichever chunk came first;
 * this pins that chunk to the piece's first one and reads the terrain before decoration, as mc.gen.structure does.
 */
final class WgCodePieces {
    private WgCodePieces() {}

    /** WorldGenRegion.getRandom of the decorated chunk. */
    static RandomSource levelRandom(WgVanilla vanilla, long seed, ChunkPos at) {
        return vanilla.randomState(seed)
                .getOrCreateRandomFactory(new ResourceLocation("worldgen_region_random"))
                .at(at.getWorldPosition());
    }

    static void settle(StructurePiece piece, WgFeatures.Region region, long seed, int index, int step) throws Exception {
        // A chest or spawner lies in one chunk; the flag only matters because the oracle decorates a chunk again
        // for the next target.
        forget(piece, "StrongholdPieces$ChestCorridor", "hasPlacedChest");
        forget(piece, "StrongholdPieces$PortalRoom", "hasPlacedSpawner");
        forget(piece, "MineshaftPieces$MineShaftCorridor", "hasPlacedSpider");
        if (piece instanceof SwampHutPiece) {
            // Mobs do not change blocks; entities() lists them.
            set(SwampHutPiece.class, piece, "spawnedWitch", true);
            set(SwampHutPiece.class, piece, "spawnedCat", true);
        }
        if (!(piece instanceof ScatteredFeaturePiece) || get(piece) >= 0) return;
        BoundingBox box = piece.getBoundingBox();
        boolean lowest = piece instanceof DesertPyramidPiece;
        long sum = 0;
        int count = 0;
        int low = Integer.MAX_VALUE;
        for (int z = box.minZ(); z <= box.maxZ(); z++) {
            for (int x = box.minX(); x <= box.maxX(); x++) {
                if (!lowest && (x >> 4 != box.minX() >> 4 || z >> 4 != box.minZ() >> 4)) continue;
                int height = region.chunk(x >> 4, z >> 4)
                        .getOrCreateHeightmapUnprimed(Heightmap.Types.WORLD_SURFACE_WG).getFirstAvailable(x & 15, z & 15);
                sum += height;
                count++;
                low = Math.min(low, height);
            }
        }
        int position = (int) (sum / count);
        int offset = 0;
        if (lowest) {
            var random = new WorldgenRandom(new XoroshiroRandomSource(0L));
            long base = random.setDecorationSeed(seed, box.minX() & ~15, box.minZ() & ~15);
            random.setFeatureSeed(base, index, step);
            position = low;
            offset = -random.nextInt(3);
        }
        set(ScatteredFeaturePiece.class, piece, "heightPosition", position);
        box.move(0, position - box.minY() + offset, 0);
    }

    /** The mobs a code piece puts into chunk `at`, in the dump's line format. */
    static void entities(StructurePiece piece, ChunkPos at, List<String> out) {
        if (piece.getClass().getName().contains("OceanMonumentPieces")) {
            elders(piece, at, out);
            return;
        }
        if (piece instanceof EndCityPieces.EndCityPiece city) {
            markers(city, at, out, EndCityPieces.class);
            return;
        }
        if (piece.getClass().getName().contains("WoodlandMansionPieces")) {
            markers((TemplateStructurePiece) piece, at, out, null);
            return;
        }
        if (!(piece instanceof SwampHutPiece hut)) return;
        BoundingBox box = hut.getBoundingBox();
        var facing = hut.getOrientation();
        // Local (2, 2, 5), as SwampHutPiece.getWorldPos computes it.
        int x = switch (facing) {
            case WEST -> box.maxX() - 5;
            case EAST -> box.minX() + 5;
            default -> box.minX() + 2;
        };
        int z = switch (facing) {
            case NORTH -> box.maxZ() - 5;
            case SOUTH -> box.minZ() + 5;
            default -> box.minZ() + 2;
        };
        BlockPos pos = new BlockPos(x, box.minY() + 2, z);
        if (!new ChunkPos(pos).equals(at)) return;
        String place = (x * 1000L + 500) + " " + pos.getY() * 1000L + " " + (z * 1000L + 500) + " 0 ";
        out.add(place + "witch");
        out.add(place + "cat");
    }

    // The elder guardians of a monument: both wing rooms and the penthouse, at fixed spots of their own boxes.
    private static void elders(StructurePiece building, ChunkPos at, List<String> out) {
        try {
            var children = building.getClass().getDeclaredField("childPieces");
            children.setAccessible(true);
            var world = StructurePiece.class.getDeclaredMethod("getWorldPos", int.class, int.class, int.class);
            world.setAccessible(true);
            for (Object child : (List<?>) children.get(building)) {
                String type = child.getClass().getSimpleName();
                int[] spot;
                if (type.equals("OceanMonumentPenthouse")) {
                    spot = new int[] {6, 1, 6};
                } else if (type.equals("OceanMonumentWingRoom")) {
                    var design = child.getClass().getDeclaredField("mainDesign");
                    design.setAccessible(true);
                    spot = design.getInt(child) == 0 ? new int[] {11, 2, 16} : new int[] {11, 5, 13};
                } else {
                    continue;
                }
                BlockPos pos = (BlockPos) world.invoke(child, spot[0], spot[1], spot[2]);
                if (!new ChunkPos(pos).equals(at)) continue;
                out.add((pos.getX() * 1000L + 500) + " " + pos.getY() * 1000L + " " + (pos.getZ() * 1000L + 500) + " 0 elder_guardian");
            }
        } catch (ReflectiveOperationException e) {
            throw new IllegalStateException(e);
        }
    }

    // Mobs and frames stand where their template's data markers are.
    private static void markers(TemplateStructurePiece piece, ChunkPos at, List<String> out, Class<?> family) {
        try {
            var template = TemplateStructurePiece.class.getDeclaredField("template");
            var settings = TemplateStructurePiece.class.getDeclaredField("placeSettings");
            template.setAccessible(true);
            settings.setAccessible(true);
            var found = ((StructureTemplate) template.get(piece)).filterBlocks(piece.templatePosition(),
                    ((StructurePlaceSettings) settings.get(piece)).copy().setBoundingBox(null), Blocks.STRUCTURE_BLOCK);
            for (var info : found) {
                String mark = info.nbt() == null ? "" : info.nbt().getString("metadata");
                BlockPos pos = info.pos();
                String kind = family == null ? mansionMob(mark)
                        : mark.startsWith("Sentry") ? "shulker" : mark.startsWith("Elytra") ? "item_frame" : null;
                if (kind == null || !new ChunkPos(pos).equals(at)) continue;
                out.add((pos.getX() * 1000L + 500) + " " + pos.getY() * 1000L + " " + (pos.getZ() * 1000L + 500) + " 0 " + kind);
            }
        } catch (ReflectiveOperationException e) {
            throw new IllegalStateException(e);
        }
    }

    private static String mansionMob(String mark) {
        return switch (mark) {
            case "Mage" -> "evoker";
            case "Warrior" -> "vindicator";
            case "Group of Allays" -> "allay";
            default -> null;
        };
    }

    // The stronghold piece classes are not visible from here.
    private static void forget(StructurePiece piece, String type, String flag) throws Exception {
        if (piece.getClass().getName().endsWith("." + type)) set(piece.getClass(), piece, flag, false);
    }

    private static int get(StructurePiece piece) throws Exception {
        Field field = ScatteredFeaturePiece.class.getDeclaredField("heightPosition");
        field.setAccessible(true);
        return field.getInt(piece);
    }

    private static void set(Class<?> owner, StructurePiece piece, String name, Object value) throws Exception {
        Field field = owner.getDeclaredField(name);
        field.setAccessible(true);
        field.set(piece, value);
    }
}
