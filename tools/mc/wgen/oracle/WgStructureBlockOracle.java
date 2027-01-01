package net.minecraft.world.level.levelgen;

import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TreeMap;
import java.util.TreeSet;
import java.util.function.Predicate;
import net.minecraft.world.level.block.entity.SpawnerBlockEntity;
import net.minecraft.commands.arguments.blocks.BlockStateParser;
import net.minecraft.core.BlockPos;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.core.registries.Registries;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.StructureManager;
import net.minecraft.world.level.WorldGenLevel;
import net.minecraft.world.level.block.entity.RandomizableContainerBlockEntity;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.chunk.ChunkGeneratorStructureState;
import net.minecraft.world.level.chunk.ProtoChunk;
import net.minecraft.world.level.chunk.UpgradeData;
import net.minecraft.world.level.levelgen.structure.BoundingBox;
import net.minecraft.world.level.levelgen.structure.PoolElementStructurePiece;
import net.minecraft.world.level.levelgen.structure.Structure;
import net.minecraft.world.level.levelgen.structure.StructurePiece;
import net.minecraft.world.level.levelgen.structure.StructureStart;

/**
 * usage: WgStructureBlockOracle &lt;village_probe dump&gt; &lt;terrain|full&gt; -- builds every dumped chunk with vanilla terrain,
 * beardifier, structure placement and the features Firn has, and compares it block by block.
 * Blocks a structure wrote must have the identical block state; the rest is compared like the feature gate.
 */
public class WgStructureBlockOracle {
    static final Set<String> SUPPORTED = Set.of(
            "pillager_outpost", "village_desert", "village_plains", "village_savanna", "village_snowy", "village_taiga",
            "buried_treasure", "monument", "mansion", "desert_pyramid", "jungle_pyramid", "swamp_hut", "igloo", "shipwreck",
            "shipwreck_beached", "ocean_ruin_cold", "ocean_ruin_warm", "ruined_portal", "ruined_portal_desert",
            "ruined_portal_jungle", "ruined_portal_swamp", "ruined_portal_mountain", "ruined_portal_ocean", "stronghold",
            "mineshaft", "mineshaft_mesa", "end_city", "bastion_remnant", "fortress", "trail_ruins", "nether_fossil", "ruined_portal_nether",
            "ancient_city");
    static final int REFERENCE_RADIUS = 8;

    record Dump(long seed, int cx, int cz, List<String> columns, Set<String> loot, List<String> entities) {}

    static final class Totals {
        int chunks;
        long blocks;
        long structureBlocks;
        long relaxed;
        long wrong;
        int containers;
        int wrongContainers;
        int entities;
        int wrongEntities;
        // Differences per "chunk kind vanilla>firn", to tell one cause from another.
        final Map<String, Integer> kinds = new TreeMap<>();
    }

    /** Vanilla starts and references of one seed. */
    static final class World {
        final WgVanilla vanilla;
        final long seed;
        final ChunkGeneratorStructureState state;
        final Map<ChunkPos, List<StructureStart>> starts = new HashMap<>();
        final StructureManager manager;

        World(WgVanilla vanilla, long seed) {
            this.vanilla = vanilla;
            this.seed = seed;
            state = vanilla.structureState(vanilla.randomState(seed), seed);
            manager = new StructureManager(null, new WorldOptions(seed, true, false), null) {
                @Override
                public List<StructureStart> startsForStructure(ChunkPos at, Predicate<Structure> wanted) {
                    return references(at, wanted);
                }
            };
        }

        List<StructureStart> startsAt(ChunkPos at) {
            return starts.computeIfAbsent(at, pos -> {
                var chunk = new ProtoChunk(pos, UpgradeData.EMPTY, vanilla.height,
                        vanilla.access.registryOrThrow(Registries.BIOME), null);
                vanilla.generator.createStructures(vanilla.access, state,
                        WgVanilla.structureManager(seed), chunk, vanilla.templates);
                var registry = vanilla.access.registryOrThrow(Registries.STRUCTURE);
                var found = new ArrayList<StructureStart>();
                for (var entry : chunk.getAllStarts().entrySet()) {
                    String name = registry.getKey(entry.getKey()).getPath();
                    if (entry.getValue().isValid() && SUPPORTED.contains(name)) found.add(entry.getValue());
                }
                return found;
            });
        }

        List<StructureStart> references(ChunkPos at, Predicate<Structure> wanted) {
            var out = new ArrayList<StructureStart>();
            for (int x = at.x - REFERENCE_RADIUS; x <= at.x + REFERENCE_RADIUS; x++) {
                for (int z = at.z - REFERENCE_RADIUS; z <= at.z + REFERENCE_RADIUS; z++) {
                    for (StructureStart start : startsAt(new ChunkPos(x, z))) {
                        if (!wanted.test(start.getStructure())) continue;
                        if (start.getBoundingBox().intersects(at.getMinBlockX(), at.getMinBlockZ(),
                                at.getMaxBlockX(), at.getMaxBlockZ())) out.add(start);
                    }
                }
            }
            return out;
        }

        private void settle(StructurePiece piece, WgFeatures.Region region, int index, int step) {
            try {
                WgCodePieces.settle(piece, region, seed, index, step);
            } catch (Exception e) {
                throw new IllegalStateException(e);
            }
        }

        /** The structure half of ChunkGenerator.applyBiomeDecoration for one step. */
        void place(int step, WorldgenRandom rnd, long decorationSeed, ChunkPos at, WgFeatures.Region region,
                WorldGenLevel level, NoiseBasedChunkGenerator generator) {
            var area = new BoundingBox(at.getMinBlockX(), region.minY + 1, at.getMinBlockZ(),
                    at.getMaxBlockX(), region.minY + region.height - 1, at.getMaxBlockZ());
            var ofStep = vanilla.access.registryOrThrow(Registries.STRUCTURE).stream()
                    .filter(s -> s.step().ordinal() == step).toList();
            for (int index = 0; index < ofStep.size(); index++) {
                Structure structure = ofStep.get(index);
                rnd.setFeatureSeed(decorationSeed, index, step);
                for (StructureStart start : references(at, s -> s == structure)) {
                    var features = region.rnd;
                    region.rnd = WgCodePieces.levelRandom(vanilla, seed, at);
                    for (var piece : start.getPieces()) settle(piece, region, index, step);
                    String piece = start.getPieces().get(0).getClass().getName();
                    // These add entities themselves while they are placed (chest carts, shulkers, item frames).
                    region.codeEntities = piece.contains("MineshaftPieces") || piece.contains("EndCityPieces")
                            || piece.contains("OceanMonumentPieces") || piece.contains("WoodlandMansionPieces");
                    region.placingStructure = true;
                    // The capped processor of trail ruins draws from the level's seed.
                    var key = vanilla.access.registryOrThrow(Registries.STRUCTURE).getKey(structure);
                    region.templateSeed = key != null && key.getPath().equals("trail_ruins") ? seed : null;
                    if (WgOceanRuins.matches(start)) WgOceanRuins.place(start, level, manager, generator, rnd, area, at, region, seed);
                    else start.placeInChunk(level, manager, generator, rnd, area, at);
                    region.placingStructure = false;
                    region.templateSeed = null;
                    region.rnd = features;
                }
            }
        }
    }

    public static void main(String[] args) throws Exception {
        List<Dump> dumps = read(Path.of(args[0]));
        boolean terrain = args[1].equals("terrain");
        String dim = args.length > 2 ? args[2] : "overworld";
        WgVanilla vanilla = new WgVanilla(dim);
        if (dim.equals("nether")) WgFeatures.dimensionType = net.minecraft.world.level.dimension.BuiltinDimensionTypes.NETHER;
        if (dim.equals("end")) WgFeatures.dimensionType = net.minecraft.world.level.dimension.BuiltinDimensionTypes.END;
        // Keeps the full vanilla block tags the line above bound.
        WgCarve.tagsBound = true;
        WgFeatures.registries = vanilla.access;
        WgSurfaceOracle.Env env = WgSurfaceOracle.env(dim);
        env.carve = true;
        if (!dim.equals("overworld")) env.buildHeight = vanilla.height.getHeight();
        Totals totals = new Totals();
        World world = null;
        Set<String> seen = new TreeSet<>();
        for (Dump dump : dumps) {
            if (world == null || world.seed != dump.seed) world = new World(vanilla, dump.seed);
            final World w = world;
            env.reset(dump.seed);
            // Pieces remember what they placed (chests, spawners); every dump builds its chunks from scratch.
            w.starts.clear();
            env.beardifier = at -> Beardifier.forStructuresInChunk(w.manager, at);
            // Terrain stage: beardifier, surface and carvers only, to separate the two halves of a difference.
            WgFeatures.hook = terrain ? (step, rnd, seed, chunk, region, level, gen) -> {} : w::place;
            WgFeatures.run(env, null, dim, terrain ? "none" : "dir", dump.cx, dump.cz);
            ChunkPos at = new ChunkPos(dump.cx, dump.cz);
            for (StructureStart start : w.references(at, s -> true)) seen.add(describe(vanilla, dump.seed, start));
            compare(dump, WgFeatures.last, totals);
            compareLoot(dump, WgFeatures.last, totals);
            if (!terrain) compareEntities(dump, w, totals);
        }
        seen.forEach(System.out::println);
        totals.kinds.entrySet().stream().sorted(Map.Entry.<String, Integer>comparingByValue().reversed()).limit(30)
                .forEach(e -> System.out.println("KIND " + e.getValue() + " " + e.getKey()));
        System.out.println("chunks " + totals.chunks + " blocks " + totals.blocks + " structure_blocks "
                + totals.structureBlocks + " reduced_name_matches " + totals.relaxed + " wrong " + totals.wrong
                + " containers " + totals.containers + " wrong_containers " + totals.wrongContainers
                + " entities " + totals.entities + " wrong_entities " + totals.wrongEntities);
        System.exit(totals.wrong == 0 && totals.wrongContainers == 0 && totals.wrongEntities == 0 && totals.chunks > 0 ? 0 : 1);
    }

    static String describe(WgVanilla vanilla, long seed, StructureStart start) {
        var registry = vanilla.access.registryOrThrow(Registries.STRUCTURE);
        var first = start.getPieces().get(0) instanceof PoolElementStructurePiece jigsaw
                ? jigsaw.getElement().toString() : start.getPieces().get(0).getClass().getSimpleName();
        ResourceLocation name = registry.getKey(start.getStructure());
        return "start " + seed + " " + name.getPath() + " " + start.getChunkPos().x + " " + start.getChunkPos().z
                + " " + first;
    }

    static List<Dump> read(Path file) throws Exception {
        List<Dump> dumps = new ArrayList<>();
        Dump current = null;
        for (String line : Files.readAllLines(file)) {
            String[] p = line.split(" ");
            if (p[0].equals("chunk")) {
                current = new Dump(Long.parseLong(p[1]), Integer.parseInt(p[2]), Integer.parseInt(p[3]),
                        new ArrayList<>(), new TreeSet<>(), new ArrayList<>());
                dumps.add(current);
            } else if (p[0].equals("loot")) {
                current.loot.add(line.substring(5));
            } else if (p[0].equals("spawner")) {
                current.loot.add(line.substring(8));
            } else if (p[0].equals("entity")) {
                current.entities.add(line.substring(7));
            } else if (current != null) {
                current.columns.add(line);
            }
        }
        return dumps;
    }

    static final Map<String, BlockState> PARSED = new HashMap<>();

    static BlockState parse(String name) {
        return PARSED.computeIfAbsent(name, n -> {
            try {
                return BlockStateParser.parseForBlock(BuiltInRegistries.BLOCK.asLookup(), n, false).blockState();
            } catch (com.mojang.brigadier.exceptions.CommandSyntaxException e) {
                return null;
            }
        });
    }

    static String reduce(String name) {
        if (name.startsWith("bee_nest")) return "air";
        if (name.startsWith("vine[")) return "vine";
        if (name.startsWith("cocoa[")) return "cocoa";
        return name;
    }

    static void compare(Dump dump, WgFeatures.Region region, Totals totals) {
        ProtoChunk chunk = (ProtoChunk) region.chunk(dump.cx, dump.cz);
        totals.chunks++;
        if (dump.columns.size() != 256) throw new IllegalStateException("incomplete dump " + dump.cx + " " + dump.cz);
        for (String column : dump.columns) {
            String[] p = column.split(" ");
            int lx = Integer.parseInt(p[0]);
            int lz = Integer.parseInt(p[1]);
            int y = region.minY + region.height - 1;
            for (int i = 2; i < p.length; i++) {
                int star = p[i].lastIndexOf('*');
                String name = p[i].substring(0, star);
                for (int run = Integer.parseInt(p[i].substring(star + 1)); run > 0; run--, y--) {
                    compareBlock(dump, region, chunk, new BlockPos(dump.cx * 16 + lx, y, dump.cz * 16 + lz), name, totals);
                }
            }
        }
    }

    static void compareBlock(Dump dump, WgFeatures.Region region, ProtoChunk chunk, BlockPos pos, String name,
            Totals totals) {
        // The stored state: ProtoChunk.getBlockState answers air for a section of nothing but cave_air.
        BlockState want = chunk.getSection(chunk.getSectionIndex(pos.getY()))
                .getBlockState(pos.getX() & 15, pos.getY() & 15, pos.getZ() & 15);
        boolean structure = region.structureCells.contains(pos);
        totals.blocks++;
        if (structure) totals.structureBlocks++;
        if (want == parse(name)) return;
        if (!structure && WgSurfaceOracle.describe(want).equals(reduce(name))) {
            totals.relaxed++;
            return;
        }
        String kind = dump.cx + "," + dump.cz + (structure ? " structure " : " other ")
                + BuiltInRegistries.BLOCK.getKey(want.getBlock()).getPath() + ">" + name;
        totals.kinds.merge(kind, 1, Integer::sum);
        if (totals.wrong++ < 30) {
            System.out.println("WRONG " + dump.seed + " " + pos.getX() + " " + pos.getY() + " " + pos.getZ()
                    + (structure ? " structure" : " other") + " vanilla=" + BlockStateParser.serialize(want)
                    + " firn=" + name);
        }
    }

    static void compareLoot(Dump dump, WgFeatures.Region region, Totals totals) {
        Set<String> want = new TreeSet<>();
        for (var entry : region.blockEntities.entrySet()) {
            BlockPos pos = entry.getKey();
            if (pos.getX() >> 4 != dump.cx || pos.getZ() >> 4 != dump.cz) continue;
            var box = entry.getValue();
            // Suspicious sand and gravel carry a loot table like a container.
            if (!(box instanceof RandomizableContainerBlockEntity
                    || box instanceof net.minecraft.world.level.block.entity.BrushableBlockEntity)) continue;
            var tag = box.saveWithoutMetadata();
            if (!tag.contains("LootTable")) continue;
            want.add(pos.getX() + " " + pos.getY() + " " + pos.getZ() + " " + tag.getLong("LootTableSeed") + " "
                    + new ResourceLocation(tag.getString("LootTable")).getPath());
        }
        for (String cart : region.cartLoot) {
            String[] p = cart.split(" ");
            if (Integer.parseInt(p[0]) >> 4 == dump.cx && Integer.parseInt(p[2]) >> 4 == dump.cz) want.add(cart);
        }
        Set<String> got = new TreeSet<>();
        // Spawners travel along as "x y z type", containers as "x y z seed table".
        for (var entry : region.blockEntities.entrySet()) {
            BlockPos pos = entry.getKey();
            if (pos.getX() >> 4 != dump.cx || pos.getZ() >> 4 != dump.cz) continue;
            if (!(entry.getValue() instanceof SpawnerBlockEntity spawner)) continue;
            var next = spawner.saveWithoutMetadata().getCompound("SpawnData").getCompound("entity").getString("id");
            want.add(pos.getX() + " " + pos.getY() + " " + pos.getZ() + " " + new ResourceLocation(next).getPath());
        }
        for (String line : dump.loot) got.add(line);
        totals.containers += want.size();
        if (want.equals(got)) return;
        totals.wrongContainers++;
        System.out.println("WRONG loot " + dump.cx + " " + dump.cz + " vanilla=" + want + " firn=" + got);
    }

    private static void onePerCage(List<String> entities) {
        var cages = new java.util.HashSet<String>();
        entities.removeIf(line -> line.endsWith(" allay") && !cages.add(line));
    }

    /** What StructureTemplate.placeEntities would create in the chunk, without creating the entities. */
    static void compareEntities(Dump dump, World world, Totals totals) throws Exception {
        ChunkPos at = new ChunkPos(dump.cx, dump.cz);
        var want = new ArrayList<String>();
        WgOceanRuins.entities(world.seed, at, want);
        for (StructureStart start : world.references(at, s -> true)) {
            for (var piece : start.getPieces()) {
                var box = piece.getBoundingBox();
                if (!box.intersects(at.getMinBlockX(), at.getMinBlockZ(), at.getMaxBlockX(), at.getMaxBlockZ())) continue;
                if (!(piece instanceof PoolElementStructurePiece jigsaw)) {
                    WgCodePieces.entities(piece, at, want);
                    continue;
                }
                WgTemplateEntities.add(world.vanilla, jigsaw.getElement(), jigsaw.getPosition(), jigsaw.getRotation(), at, want);
            }
        }
        var got = new ArrayList<>(dump.entities);
        // A cage holds one to three allays, drawn from a random the generators do not share.
        onePerCage(want);
        onePerCage(got);
        want.sort(null);
        got.sort(null);
        totals.entities += want.size();
        if (want.equals(got)) return;
        totals.wrongEntities++;
        System.out.println("WRONG entities " + dump.cx + " " + dump.cz + " vanilla=" + want + " firn=" + got);
    }
}
