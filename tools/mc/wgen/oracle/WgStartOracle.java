import java.io.PrintStream;
import java.util.List;
import net.minecraft.core.registries.Registries;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.chunk.ProtoChunk;
import net.minecraft.world.level.chunk.UpgradeData;
import net.minecraft.world.level.levelgen.WgVanilla;
import net.minecraft.world.level.levelgen.structure.TemplateStructurePiece;
import net.minecraft.world.level.levelgen.structure.PoolElementStructurePiece;
import net.minecraft.world.level.levelgen.structure.Structure;
import net.minecraft.world.level.levelgen.structure.StructurePiece;
import net.minecraft.world.level.levelgen.structure.StructureStart;
import net.minecraft.world.level.levelgen.structure.placement.ConcentricRingsStructurePlacement;

/**
 * usage: WgStartOracle &lt;out&gt; &lt;dim&gt; &lt;range&gt; &lt;pieces 0|1&gt; &lt;seed&gt;... -- runs ChunkGenerator.createStructures
 * and prints the starts of the listed structures in the line format of start_probe.fi.
 */
public class WgStartOracle {
    // Firn prints in structure set order (the set names sorted), so this list follows it.
    static final List<String> NAMES = List.of(
            "ancient_city", "buried_treasure", "monument", "mansion", "desert_pyramid", "end_city", "igloo", "jungle_pyramid", "mineshaft", "mineshaft_mesa", "bastion_remnant", "fortress", "trail_ruins",
            "nether_fossil", "ocean_ruin_cold", "ocean_ruin_warm",
            "pillager_outpost", "ruined_portal", "ruined_portal_desert", "ruined_portal_jungle", "ruined_portal_mountain",
            "ruined_portal_nether", "ruined_portal_ocean", "ruined_portal_swamp", "shipwreck", "shipwreck_beached", "stronghold", "swamp_hut",
            "village_desert", "village_plains", "village_savanna", "village_snowy", "village_taiga");

    public static void main(String[] args) throws Exception {
        PrintStream out = new PrintStream(args[0]);
        WgVanilla vanilla = new WgVanilla(args[1]);
        int range = Integer.parseInt(args[2]);
        boolean pieces = args[3].equals("1");
        var structures = vanilla.access.registryOrThrow(Registries.STRUCTURE);
        for (int a = 4; a < args.length; a++) {
            long seed = Long.parseLong(args[a]);
            var random = vanilla.randomState(seed);
            var state = vanilla.structureState(random, seed);
            state.ensureStructuresGenerated();
            for (var set : state.possibleStructureSets()) {
                if (set.value().placement() instanceof ConcentricRingsStructurePlacement rings) {
                    for (ChunkPos p : state.getRingPositionsFor(rings)) out.println("ring " + seed + " " + p.x + " " + p.z);
                }
            }
            var manager = WgVanilla.structureManager(seed);
            for (int x = -range; x < range; x++) {
                for (int z = -range; z < range; z++) {
                    var chunk = new ProtoChunk(new ChunkPos(x, z), UpgradeData.EMPTY, vanilla.height,
                            vanilla.access.registryOrThrow(Registries.BIOME), null);
                    vanilla.generator.createStructures(vanilla.access, state, manager, chunk, vanilla.templates);
                    for (String name : NAMES) {
                        Structure structure = structures.get(new net.minecraft.resources.ResourceLocation(name));
                        StructureStart start = chunk.getStartForStructure(structure);
                        if (start == null || !start.isValid()) continue;
                        out.println("start " + seed + " " + name + " " + x + " " + z + " " + start.getPieces().size());
                        if (pieces) for (StructurePiece piece : start.getPieces()) {
                            if (piece instanceof PoolElementStructurePiece jigsaw) print(out, jigsaw);
                            else printCode(out, piece);
                        }
                    }
                }
            }
        }
        out.close();
    }

    /** Heading as Firn numbers it: north, east, south, west; -1 for none. */
    static int heading(StructurePiece p) {
        var facing = p.getOrientation();
        return facing == null ? -1 : (facing.get2DDataValue() + 2) % 4;
    }

    static void printCode(PrintStream out, StructurePiece p) {
        var b = p.getBoundingBox();
        int turn = p instanceof TemplateStructurePiece template
                ? template.placeSettings().getRotation().ordinal() : heading(p);
        out.println("  c " + turn + " " + b.minX() + " " + b.minY() + " " + b.minZ() + " " + b.maxX() + " "
                + b.maxY() + " " + b.maxZ());
    }

    static void print(PrintStream out, PoolElementStructurePiece p) {
        var at = p.getPosition();
        var b = p.getBoundingBox();
        out.println("  p " + at.getX() + " " + at.getY() + " " + at.getZ() + " " + p.getRotation().ordinal() + " "
                + p.getGroundLevelDelta() + " " + b.minX() + " " + b.minY() + " " + b.minZ() + " " + b.maxX() + " "
                + b.maxY() + " " + b.maxZ() + " " + p.getJunctions().size());
        for (var j : p.getJunctions()) out.println("    j " + j.getSourceX() + " " + j.getSourceGroundY() + " " + j.getSourceZ());
    }
}
