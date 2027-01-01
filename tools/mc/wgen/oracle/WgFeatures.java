package net.minecraft.world.level.levelgen;

import java.io.PrintStream;
import java.lang.reflect.InvocationHandler;
import java.lang.reflect.Method;
import java.lang.reflect.Proxy;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.function.Function;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.core.HolderSet;
import net.minecraft.core.registries.Registries;
import net.minecraft.resources.ResourceKey;
import net.minecraft.util.RandomSource;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.chunk.UpgradeData;
import net.minecraft.world.level.LevelHeightAccessor;
import net.minecraft.world.level.WorldGenLevel;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.biome.BiomeManager;
import net.minecraft.world.level.biome.Climate;
import net.minecraft.world.level.biome.MultiNoiseBiomeSource;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.levelgen.GenerationStep;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.level.block.EntityBlock;
import net.minecraft.world.level.chunk.ChunkAccess;
import net.minecraft.world.level.chunk.ChunkStatus;
import net.minecraft.world.level.chunk.ProtoChunk;
import net.minecraft.world.level.levelgen.feature.OreFeature;
import net.minecraft.world.level.levelgen.feature.ScatteredOreFeature;
import net.minecraft.world.level.levelgen.placement.PlacedFeature;

public class WgFeatures {
    /** Runs before the features of a decoration step of chunk (nx, nz), as ChunkGenerator does for structures. */
    interface StepHook {
        void place(int step, WorldgenRandom rnd, long decorationSeed, ChunkPos chunk, Region region, WorldGenLevel level, NoiseBasedChunkGenerator gen);
    }

    static StepHook hook;
    // Template placement looks block states up through the level.
    static net.minecraft.core.RegistryAccess registries;
    static Region last;
    // The dimension type a fake level reports; the structure oracle switches it for nether and end.
    static net.minecraft.resources.ResourceKey<net.minecraft.world.level.dimension.DimensionType> dimensionType =
            net.minecraft.world.level.dimension.BuiltinDimensionTypes.OVERWORLD;
    static long key(int x, int z) {
        return ((long) x << 32) ^ (z & 0xffffffffL);
    }

    static class Region {
        Map<Long, WgSurfaceOracle.Built> grid;
        int centerX;
        int centerZ;
        long seed;
        int minY;
        int height;
        BiomeManager bm;
        BiomeManager.NoiseBiomeSource nbs;
        RandomSource rnd = new XoroshiroRandomSource(0L);
        boolean setOn;
        String setFile;
        // Non-null with structures: containers need their block entity to draw the loot seed.
        // Always kept: vanilla only draws a loot or spawner seed when the block entity exists.
        final Map<BlockPos, BlockEntity> blockEntities = new HashMap<>();
        // Positions a structure wrote and no feature overwrote since.
        Set<BlockPos> structureCells = new java.util.HashSet<>();
        boolean placingStructure;
        // Set while a code piece is placed that adds entities itself (mineshaft chest carts).
        boolean codeEntities;
        // Their loot, as "x y z seed table".
        final List<String> cartLoot = new java.util.ArrayList<>();
        // Set while a template piece is placed whose processors ask the level for the world seed.
        Long templateSeed;
        ChunkAccess empty;

        void set(BlockPos p, BlockState st) {
            if (placingStructure) structureCells.add(p.immutable());
            else structureCells.remove(p);
            ChunkAccess c = chunk(p.getX() >> 4, p.getZ() >> 4);
            // As in a vanilla chunk, the block entity stays while the block does (water running into a chest).
            if (!c.getBlockState(p).is(st.getBlock())) blockEntities.remove(p);
            c.setBlockState(p, st, false);
            for (java.util.Map.Entry<Heightmap.Types, Heightmap> en : c.getHeightmaps()) {
                // Vanilla leaves the worldgen heightmaps as the carvers left them; ores and paths read them.
                boolean frozen = en.getKey() == Heightmap.Types.WORLD_SURFACE_WG || en.getKey() == Heightmap.Types.OCEAN_FLOOR_WG;
                if (!frozen) en.getValue().update(p.getX() & 15, p.getY(), p.getZ() & 15, st);
            }
        }

        void addCart(net.minecraft.world.entity.vehicle.AbstractMinecartContainer cart) {
            var tag = new net.minecraft.nbt.CompoundTag();
            cart.saveWithoutId(tag);
            var at = cart.blockPosition();
            cartLoot.add(at.getX() + " " + at.getY() + " " + at.getZ() + " " + tag.getLong("LootTableSeed") + " "
                    + new net.minecraft.resources.ResourceLocation(tag.getString("LootTable")).getPath());
        }

        ChunkAccess chunk(int x, int z) {
            WgSurfaceOracle.Built b = grid.get(key(x, z));
            // Processors read every template position, also ones outside the grid that they will not place.
            if (b == null && placingStructure) return empty;
            if (b == null) throw new IllegalStateException("chunk outside grid " + x + "," + z);
            return b.chunk;
        }

        BlockEntity blockEntity(BlockPos p) {
            BlockState st = chunk(p.getX() >> 4, p.getZ() >> 4).getBlockState(p);
            if (!(st.getBlock() instanceof EntityBlock owner)) return null;
            return blockEntities.computeIfAbsent(p.immutable(), at -> owner.newBlockEntity(at, st));
        }

        boolean canWrite(BlockPos p) {
            return Math.abs((p.getX() >> 4) - centerX) <= 1 && Math.abs((p.getZ() >> 4) - centerZ) <= 1;
        }
    }

    static WorldGenLevel level(Region r) {
        InvocationHandler h = (proxy, m, args) -> {
            String n = m.getName();
            int argc = args == null ? 0 : args.length;
            switch (n) {
                case "toString": return "WgRegion";
                case "hashCode": return System.identityHashCode(proxy);
                case "equals": return proxy == args[0];
                case "getMinBuildHeight": return r.minY;
                case "getSeaLevel": return 63;
                // Mobs of code pieces ask for it in finalizeSpawn; the value changes no block.
                case "getCurrentDifficultyAt": return new net.minecraft.world.DifficultyInstance(net.minecraft.world.Difficulty.NORMAL, 0L, 0L, 0f);
                case "getHeight":
                    if (argc == 0) return r.height;
                    if (argc == 3) {
                        int x = (Integer) args[1];
                        int z = (Integer) args[2];
                        return r.chunk(x >> 4, z >> 4).getHeight((Heightmap.Types) args[0], x & 15, z & 15) + 1;
                    }
                    break;
                case "getSeed": return r.seed;
                case "registryAccess": return registries;
                case "enabledFeatures": return net.minecraft.world.flag.FeatureFlags.DEFAULT_FLAGS;
                case "getBiomeManager": return r.bm;
                case "ensureCanWrite": return r.canWrite((BlockPos) args[0]);
                case "getBlockState": {
                    BlockPos p = (BlockPos) args[0];
                    return r.chunk(p.getX() >> 4, p.getZ() >> 4).getBlockState(p);
                }
                case "setBlock": {
                    BlockPos p = (BlockPos) args[0];
                    if (!r.canWrite(p)) return false;
                    if (r.setOn) {
                        try {
                            java.nio.file.Files.write(java.nio.file.Paths.get(r.setFile), ("SET " + p.getX() + " " + p.getY() + " " + p.getZ() + " " + net.minecraft.core.registries.BuiltInRegistries.BLOCK.getKey(((BlockState) args[1]).getBlock()).getPath() + "\n").getBytes(), java.nio.file.StandardOpenOption.CREATE, java.nio.file.StandardOpenOption.APPEND);
                        } catch (java.io.IOException ex) {
                        }
                    }
                    r.set(p, (BlockState) args[1]);
                    return true;
                }
                case "destroyBlock": {
                    BlockPos p = (BlockPos) args[0];
                    BlockState bs = r.chunk(p.getX() >> 4, p.getZ() >> 4).getBlockState(p);
                    if (bs.isAir()) return false;
                    if (!r.canWrite(p)) return false;
                    r.set(p, bs.getFluidState().createLegacyBlock());
                    return true;
                }
                case "getFluidState": {
                    BlockPos p = (BlockPos) args[0];
                    return r.chunk(p.getX() >> 4, p.getZ() >> 4).getBlockState(p).getFluidState();
                }
                case "isStateAtPosition": {
                    BlockPos p = (BlockPos) args[0];
                    return ((java.util.function.Predicate<net.minecraft.world.level.block.state.BlockState>) args[1]).test(r.chunk(p.getX() >> 4, p.getZ() >> 4).getBlockState(p));
                }
                case "isFluidAtPosition": {
                    BlockPos p = (BlockPos) args[0];
                    return ((java.util.function.Predicate<net.minecraft.world.level.material.FluidState>) args[1]).test(r.chunk(p.getX() >> 4, p.getZ() >> 4).getBlockState(p).getFluidState());
                }
                case "getBlockEntity": {
                    if (args.length == 2) return java.util.Optional.empty();
                    return r.blockEntity((BlockPos) args[0]);
                }
                case "scheduleTick": return null;
                case "blockUpdated": return null;
                case "isClientSide": return false;
                case "dimensionType": return registries.registryOrThrow(Registries.DIMENSION_TYPE)
                        .getOrThrow(dimensionType);
                case "levelEvent": return null;
                case "gameEvent": return null;
                case "playSound": return null;
                case "setCurrentlyGenerating": return null;
                case "getLevel":
                    // Template placement skips an entity it cannot create; mobs do not change any block.
                    if (r.placingStructure && r.templateSeed == null && !r.codeEntities) throw new IllegalStateException("no entities");
                    if (r.templateSeed != null) fakeSeed = r.templateSeed;
                    return fakeLevel();
                case "addFreshEntity":
                    if (args[0] instanceof net.minecraft.world.entity.vehicle.AbstractMinecartContainer cart) r.addCart(cart);
                    return true;
                case "getRandom": return r.rnd;
                case "getBrightness": return 0;
                case "getRawBrightness": return 0;
                case "hasChunk": return r.grid.containsKey(key((Integer) args[0], (Integer) args[1]));
                case "hasChunkAt": {
                    if (args[0] instanceof BlockPos p) return r.grid.containsKey(key(p.getX() >> 4, p.getZ() >> 4));
                    return r.grid.containsKey(key(((Integer) args[0]) >> 4, ((Integer) args[1]) >> 4));
                }
                case "getNoiseBiome": return r.nbs.getNoiseBiome((Integer) args[0], (Integer) args[1], (Integer) args[2]);
                case "getChunk":
                    if (args[0] instanceof BlockPos p) return r.chunk(p.getX() >> 4, p.getZ() >> 4);
                    return r.chunk((Integer) args[0], (Integer) args[1]);
                default:
                    break;
            }
            if (m.isDefault()) return InvocationHandler.invokeDefault(proxy, m, args);
            throw new UnsupportedOperationException(n + "/" + argc);
        };
        return (WorldGenLevel) Proxy.newProxyInstance(WgFeatures.class.getClassLoader(), new Class<?>[]{WorldGenLevel.class}, h);
    }

    private static net.minecraft.server.level.ServerLevel fakeLevelInstance;
    private static volatile long fakeSeed;

    static synchronized net.minecraft.server.level.ServerLevel fakeLevel() {
        if (fakeLevelInstance != null) return fakeLevelInstance;
        try {
            Class<?> uc = Class.forName("sun.misc.Unsafe");
            java.lang.reflect.Field uf = uc.getDeclaredField("theUnsafe");
            uf.setAccessible(true);
            Object u = uf.get(null);
            Method alloc = uc.getMethod("allocateInstance", Class.class);
            net.minecraft.server.MinecraftServer server = (net.minecraft.server.MinecraftServer) alloc.invoke(u, net.minecraft.server.dedicated.DedicatedServer.class);
            net.minecraft.world.level.storage.WorldData wd = (net.minecraft.world.level.storage.WorldData) Proxy.newProxyInstance(WgFeatures.class.getClassLoader(), new Class<?>[]{net.minecraft.world.level.storage.WorldData.class}, (px, mm, aa) -> switch (mm.getName()) {
                case "enabledFeatures" -> net.minecraft.world.flag.FeatureFlags.DEFAULT_FLAGS;
                case "worldGenOptions" -> new net.minecraft.world.level.levelgen.WorldOptions(fakeSeed, true, false);
                default -> null;
            });
            java.lang.reflect.Field wf = net.minecraft.server.MinecraftServer.class.getDeclaredField("worldData");
            wf.setAccessible(true);
            wf.set(server, wd);
            net.minecraft.server.level.ServerLevel lv = (net.minecraft.server.level.ServerLevel) alloc.invoke(u, net.minecraft.server.level.ServerLevel.class);
            java.lang.reflect.Field sf = net.minecraft.server.level.ServerLevel.class.getDeclaredField("server");
            sf.setAccessible(true);
            sf.set(lv, server);
            // Entities created through the fake level (end city shulkers) draw their ids from it.
            java.lang.reflect.Field rf = net.minecraft.world.level.Level.class.getDeclaredField("threadSafeRandom");
            rf.setAccessible(true);
            rf.set(lv, RandomSource.createThreadSafe());
            // Filling an item frame plays a sound to nobody.
            Object players = alloc.invoke(u, net.minecraft.server.dedicated.DedicatedPlayerList.class);
            java.lang.reflect.Field pf = net.minecraft.server.players.PlayerList.class.getDeclaredField("players");
            pf.setAccessible(true);
            pf.set(players, new java.util.ArrayList<>());
            java.lang.reflect.Field lf = net.minecraft.server.MinecraftServer.class.getDeclaredField("playerList");
            lf.setAccessible(true);
            lf.set(server, players);
            fakeLevelInstance = lv;
            return lv;
        } catch (ReflectiveOperationException ex) {
            throw new RuntimeException(ex);
        }
    }

    @SuppressWarnings("unchecked")
    public static void run(WgSurfaceOracle.Env e, PrintStream out, String dim, String filter, int cx, int cz) throws Exception {
        WgCarve.bindTags();
        Function<ResourceKey<Biome>, Holder<Biome>> toHolder = e::biomeOf;
        Climate.ParameterList<Holder<Biome>> hl = (Climate.ParameterList<Holder<Biome>>) e.ap.invoke(e.provider, toHolder);
        net.minecraft.world.level.biome.BiomeSource src = e.endSrc != null ? e.endSrc : MultiNoiseBiomeSource.createFromList(hl);
        NoiseBasedChunkGenerator gen = new NoiseBasedChunkGenerator(src, e.ngsHolder);
        java.lang.reflect.Field ff = net.minecraft.world.level.chunk.ChunkGenerator.class.getDeclaredField("featuresPerStep");
        ff.setAccessible(true);
        List<?> steps = (List<?>) ((java.util.function.Supplier<?>) ff.get(gen)).get();
        Class<?> sd = Class.forName("net.minecraft.world.level.biome.FeatureSorter$StepFeatureData");
        Method featuresM = sd.getDeclaredMethod("features");
        Method indexM = sd.getDeclaredMethod("indexMapping");
        featuresM.setAccessible(true);
        indexM.setAccessible(true);
        if (filter.equals("order")) {
            Map<PlacedFeature, String> names = new java.util.IdentityHashMap<>();
            e.prov.lookupOrThrow(Registries.PLACED_FEATURE).listElements().forEach(h -> names.put(h.value(), h.key().location().getPath()));
            for (int j = 0; j < steps.size(); j++) {
                List<PlacedFeature> fs = (List<PlacedFeature>) featuresM.invoke(steps.get(j));
                for (int k = 0; k < fs.size(); k++) out.println(j + " " + k + " " + names.get(fs.get(k)));
            }
            return;
        }
        int minY = e.ngs.noiseSettings().minY();
        int height = Math.max(e.buildHeight, e.ngs.noiseSettings().height());
        Region r = new Region();
        last = r;
        r.grid = new HashMap<>();
        r.seed = e.seed;
        r.empty = new ProtoChunk(new ChunkPos(0, 0), UpgradeData.EMPTY, LevelHeightAccessor.create(minY, height), e.biomeReg, null);
        r.minY = minY;
        r.height = height;
        for (int dx = -2; dx <= 2; dx++)
            for (int dz = -2; dz <= 2; dz++) r.grid.put(key(cx + dx, cz + dz), e.build(cx + dx, cz + dz));
        // Decoration runs on carved chunks: their setBlockState no longer touches the worldgen heightmaps.
        for (WgSurfaceOracle.Built b : r.grid.values()) ((ProtoChunk) b.chunk).setStatus(ChunkStatus.CARVERS);
        int fillMinY = minY >> 2;
        int fillMaxY = fillMinY + (height >> 2);
        BiomeManager.NoiseBiomeSource nbs = (qx, qy, qz) -> {
            WgSurfaceOracle.Built b = r.grid.get(key(qx >> 2, qz >> 2));
            int cy = Math.max(fillMinY, Math.min(fillMaxY - 1, qy));
            if (b == null) throw new IllegalStateException("biome outside grid");
            return e.biomeOf(b.memo.get(qx + "," + cy + "," + qz));
        };
        r.nbs = nbs;
        r.bm = new BiomeManager(nbs, BiomeManager.obfuscateSeed(e.seed));
        WorldGenLevel level = level(r);
        boolean oresOnly = filter.equals("ore");
        boolean dirOnly = filter.equals("dir") || filter.equals("none");
        Set<String> allowed = new java.util.HashSet<>();
        if (filter.equals("dir")) {
            String d = System.getProperty("wg.ftdir");
            String[] fl = new java.io.File(d).list();
            if (fl != null) for (String f : fl) if (f.endsWith(".json")) allowed.add(f.substring(0, f.length() - 5));
        }
        Map<PlacedFeature, String> pfNames = new java.util.IdentityHashMap<>();
        e.prov.lookupOrThrow(Registries.PLACED_FEATURE).listElements().forEach(h -> pfNames.put(h.value(), h.key().location().getPath()));
        java.util.Set<String> failed = new java.util.TreeSet<>();
        final boolean[] dbgOn = new boolean[1];
        final int[] dbgIdx = new int[1];
        final String dbgFile = System.getProperty("wg.drawlog");
        final String dbgSel = System.getProperty("wg.drawsel");
        WorldgenRandom rnd = new WorldgenRandom(new XoroshiroRandomSource(0L)) {
            @Override
            public int next(int bits) {
                int v = super.next(bits);
                if (dbgOn[0]) {
                    StackTraceElement[] st = new Throwable().getStackTrace();
                    StringBuilder sb = new StringBuilder();
                    for (int q = 1; q < Math.min(st.length, 6); q++) sb.append(st[q].getClassName().replaceAll(".*\\.", "")).append(".").append(st[q].getMethodName()).append(":").append(st[q].getLineNumber()).append(" ");
                    try {
                        java.nio.file.Files.write(java.nio.file.Paths.get(dbgFile), ("D " + (dbgIdx[0]++) + " " + bits + " " + v + " " + sb + "\n").getBytes(), java.nio.file.StandardOpenOption.CREATE, java.nio.file.StandardOpenOption.APPEND);
                    } catch (java.io.IOException ex) {
                    }
                }
                return v;
            }
        };
        for (int dz = -1; dz <= 1; dz++) {
            for (int dx = -1; dx <= 1; dx++) {
                int nx = cx + dx;
                int nz = cz + dz;
                r.centerX = nx;
                r.centerZ = nz;
                BlockPos origin = new BlockPos(nx * 16, minY, nz * 16);
                long l = rnd.setDecorationSeed(e.seed, origin.getX(), origin.getZ());
                Set<Holder<Biome>> set = new LinkedHashSet<>();
                for (int ax = -1; ax <= 1; ax++)
                    for (int az = -1; az <= 1; az++)
                        for (ResourceKey<Biome> k : r.grid.get(key(nx + ax, nz + az)).memo.values()) set.add(e.biomeOf(k));
                for (int j = 0; j < Math.max(steps.size(), GenerationStep.Decoration.values().length); j++) {
                    if (hook != null) hook.place(j, rnd, l, new ChunkPos(nx, nz), r, level, gen);
                    if (j >= steps.size()) continue;
                    java.util.TreeSet<Integer> idx = new java.util.TreeSet<>();
                    java.util.function.ToIntFunction<PlacedFeature> mapping = (java.util.function.ToIntFunction<PlacedFeature>) indexM.invoke(steps.get(j));
                    for (Holder<Biome> b : set) {
                        List<HolderSet<PlacedFeature>> bl = b.value().getGenerationSettings().features();
                        if (j >= bl.size()) continue;
                        bl.get(j).stream().map(Holder::value).forEach(pf -> idx.add(mapping.applyAsInt(pf)));
                    }
                    List<PlacedFeature> fs = (List<PlacedFeature>) featuresM.invoke(steps.get(j));
                    for (int n : idx) {
                        PlacedFeature pf = fs.get(n);
                        if (oresOnly) {
                            Object f = pf.feature().value().feature();
                            if (!(f instanceof OreFeature) && !(f instanceof ScatteredOreFeature)) continue;
                        }
                        if (dirOnly && !allowed.contains(pfNames.get(pf))) continue;
                        rnd.setFeatureSeed(l, n, j);
                        try {
                            dbgOn[0] = dbgSel != null && dbgSel.equals(nx + ":" + nz + ":" + j + ":" + n);
                            dbgIdx[0] = 0;
                            r.setOn = dbgOn[0] && System.getProperty("wg.setlog") != null;
                            r.setFile = dbgFile;
                            if (dbgOn[0] && System.getProperty("wg.colprobe") != null) {
                                String[] cp = System.getProperty("wg.colprobe").split(":");
                                StringBuilder cs = new StringBuilder("COL");
                                for (int yy = Integer.parseInt(cp[2]); yy <= Integer.parseInt(cp[3]); yy++) {
                                    BlockPos cpos = new BlockPos(Integer.parseInt(cp[0]), yy, Integer.parseInt(cp[1]));
                                    cs.append(" ").append(yy).append("=").append(net.minecraft.core.registries.BuiltInRegistries.BLOCK.getKey(level.getBlockState(cpos).getBlock()).getPath()).append("/s").append(level.getBlockState(cpos).isSolid() ? 1 : 0).append("/").append(level.getBiome(cpos).unwrapKey().get().location().getPath());
                                }
                                java.nio.file.Files.write(java.nio.file.Paths.get(dbgFile), (cs + "\n").getBytes(), java.nio.file.StandardOpenOption.CREATE, java.nio.file.StandardOpenOption.APPEND);
                            }
                            pf.placeWithBiomeCheck(level, gen, rnd, origin);
                            dbgOn[0] = false;
                            r.setOn = false;
                            if (System.getProperty("wg.cntlog") != null) {
                                java.nio.file.Files.write(java.nio.file.Paths.get(System.getProperty("wg.cntlog")), ("CNT " + cx + " " + cz + " " + nx + " " + nz + " " + j + " " + n + " " + rnd.getCount() + " " + pfNames.get(pf) + "\n").getBytes(), java.nio.file.StandardOpenOption.CREATE, java.nio.file.StandardOpenOption.APPEND);
                            }
                        } catch (RuntimeException ex) {
                            if (dirOnly) throw ex;
                            failed.add(pfNames.get(pf) + ":" + ex.getClass().getSimpleName() + ":" + String.valueOf(ex.getMessage()).split("\n")[0]);
                        }
                    }
                }
            }
        }
        for (String f : failed) System.err.println("FAILED " + f);
        if (out != null) WgSurfaceOracle.dump(out, r.grid.get(key(cx, cz)).chunk, e.seed, cx, cz, minY, height);
    }
}
