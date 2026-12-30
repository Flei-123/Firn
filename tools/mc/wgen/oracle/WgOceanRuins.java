package net.minecraft.world.level.levelgen;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import net.minecraft.core.BlockPos;
import net.minecraft.util.RandomSource;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.StructureManager;
import net.minecraft.world.level.WorldGenLevel;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.chunk.ChunkGenerator;
import net.minecraft.world.level.levelgen.structure.BoundingBox;
import net.minecraft.world.level.levelgen.structure.StructurePiece;
import net.minecraft.world.level.levelgen.structure.StructureStart;
import net.minecraft.world.level.levelgen.structure.structures.OceanRuinPieces;

/**
 * Ocean ruins create their drowned from a ServerLevel, which the oracle does not have. The marker is renamed so that
 * vanilla skips it, and the one block it would set afterwards is set here, piece by piece as vanilla orders them.
 */
final class WgOceanRuins {
    private static final String MARKER = "drowned";
    private static final String SILENCED = "drowned_silenced";
    private static final int SEA_LEVEL = 63;
    // Per decorated chunk and start: a later chunk moves the piece, so the positions are noted while placing.
    private static final Map<String, Map<BoundingBox, List<String>>> DROWNED = new HashMap<>();

    private WgOceanRuins() {}

    static boolean matches(StructureStart start) {
        return start.getPieces().get(0) instanceof OceanRuinPieces.OceanRuinPiece;
    }

    static void place(StructureStart start, WorldGenLevel level, StructureManager manager, ChunkGenerator generator,
            RandomSource random, BoundingBox area, ChunkPos at, WgFeatures.Region region, long seed) {
        BoundingBox first = start.getPieces().get(0).getBoundingBox();
        BlockPos center = first.getCenter();
        BlockPos pivot = new BlockPos(center.getX(), first.minY(), center.getZ());
        region.templateSeed = seed;
        var noted = new ArrayList<String>();
        DROWNED.computeIfAbsent(key(seed, at), k -> new HashMap<>()).put(start.getBoundingBox(), noted);
        for (StructurePiece piece : start.getPieces()) {
            if (!piece.getBoundingBox().intersects(area)) continue;
            markers((OceanRuinPieces.OceanRuinPiece) piece, MARKER, area)
                    .forEach(info -> info.nbt().putString("metadata", SILENCED));
            piece.postProcess(level, manager, generator, random, area, at, pivot);
            for (var info : markers((OceanRuinPieces.OceanRuinPiece) piece, SILENCED, area)) {
                var block = info.pos().getY() > SEA_LEVEL ? Blocks.AIR : Blocks.WATER;
                level.setBlock(info.pos(), block.defaultBlockState(), 2);
                BlockPos pos = info.pos();
                noted.add((pos.getX() * 1000L + 500) + " " + pos.getY() * 1000L + " " + (pos.getZ() * 1000L + 500)
                        + " 0 drowned");
            }
        }
        region.templateSeed = null;
    }

    static void entities(long seed, ChunkPos at, List<String> out) {
        DROWNED.getOrDefault(key(seed, at), Map.of()).values().forEach(out::addAll);
    }

    private static String key(long seed, ChunkPos at) {
        return seed + " " + at.x + " " + at.z;
    }

    private static List<net.minecraft.world.level.levelgen.structure.templatesystem.StructureTemplate.StructureBlockInfo>
            markers(OceanRuinPieces.OceanRuinPiece piece, String name, BoundingBox area) {
        // The piece's own settings still carry the box of the last chunk it was placed in.
        var settings = piece.placeSettings().copy().setBoundingBox(area);
        return piece.template().filterBlocks(piece.templatePosition(), settings, Blocks.STRUCTURE_BLOCK).stream()
                .filter(info -> info.nbt() != null && name.equals(info.nbt().getString("metadata")))
                .toList();
    }
}
