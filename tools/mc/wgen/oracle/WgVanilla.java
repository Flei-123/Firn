package net.minecraft.world.level.levelgen;

import java.nio.file.Files;
import java.util.Collection;
import java.util.List;
import java.util.Map;
import java.util.stream.Collectors;
import net.minecraft.SharedConstants;
import net.minecraft.core.Holder;
import net.minecraft.core.Registry;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.core.registries.Registries;
import net.minecraft.resources.RegistryDataLoader;
import net.minecraft.resources.ResourceKey;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.RegistryLayer;
import net.minecraft.server.packs.PackResources;
import net.minecraft.server.packs.PackType;
import net.minecraft.server.packs.repository.ServerPacksSource;
import net.minecraft.server.packs.resources.MultiPackResourceManager;
import net.minecraft.tags.TagKey;
import net.minecraft.tags.TagLoader;
import net.minecraft.tags.TagManager;
import net.minecraft.util.datafix.DataFixers;
import net.minecraft.world.level.LevelHeightAccessor;
import net.minecraft.world.level.StructureManager;
import net.minecraft.world.level.biome.MultiNoiseBiomeSource;
import net.minecraft.world.level.biome.MultiNoiseBiomeSourceParameterLists;
import net.minecraft.world.level.biome.TheEndBiomeSource;
import net.minecraft.world.level.chunk.ChunkGeneratorStructureState;
import net.minecraft.world.level.levelgen.structure.templatesystem.StructureTemplateManager;
import net.minecraft.world.level.storage.LevelStorageSource;

/** One vanilla 1.20.1 dimension as the server builds it: registries loaded from the data pack, tags bound. */
public final class WgVanilla {
    public final RegistryAccess.Frozen access;
    public final NoiseBasedChunkGenerator generator;
    public final StructureTemplateManager templates;
    public final LevelHeightAccessor height;

    public WgVanilla() throws Exception {
        this("overworld");
    }

    /** dim is "overworld", "nether" or "end". */
    public WgVanilla(String dim) throws Exception {
        height = dim.equals("overworld") ? LevelHeightAccessor.create(-64, 384) : LevelHeightAccessor.create(0, 256);
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        var source = ServerPacksSource.class.getDeclaredMethod("createVanillaPackSource");
        source.setAccessible(true);
        var pack = (PackResources) source.invoke(null);
        var resources = new MultiPackResourceManager(PackType.SERVER_DATA, List.of(pack));
        var layers = RegistryLayer.createRegistryAccess();
        var worldgen = RegistryDataLoader.load(resources, layers.getAccessForLoading(RegistryLayer.WORLDGEN), RegistryDataLoader.WORLDGEN_REGISTRIES);
        access = layers.replaceFrom(RegistryLayer.WORLDGEN, worldgen).compositeAccess();
        bindTags(access.registryOrThrow(Registries.BIOME), resources);
        bindTags(BuiltInRegistries.BLOCK, resources);
        // Structures test fluids by tag (ocean ruins sink through water).
        bindTags(BuiltInRegistries.FLUID, resources);
        var noise = access.registryOrThrow(Registries.NOISE_SETTINGS);
        if (dim.equals("end")) {
            generator = new NoiseBasedChunkGenerator(TheEndBiomeSource.create(access.lookupOrThrow(Registries.BIOME)),
                    noise.getHolderOrThrow(NoiseGeneratorSettings.END));
        } else {
            boolean nether = dim.equals("nether");
            var preset = access.registryOrThrow(Registries.MULTI_NOISE_BIOME_SOURCE_PARAMETER_LIST).getHolderOrThrow(
                    nether ? MultiNoiseBiomeSourceParameterLists.NETHER : MultiNoiseBiomeSourceParameterLists.OVERWORLD);
            generator = new NoiseBasedChunkGenerator(MultiNoiseBiomeSource.createFromPreset(preset),
                    noise.getHolderOrThrow(nether ? NoiseGeneratorSettings.NETHER : NoiseGeneratorSettings.OVERWORLD));
        }
        var storage = LevelStorageSource.createDefault(Files.createTempDirectory("wgstorage")).createAccess("w");
        templates = new StructureTemplateManager(resources, storage, DataFixers.getDataFixer(), BuiltInRegistries.BLOCK.asLookup());
    }

    private static <T> void bindTags(Registry<T> registry, MultiPackResourceManager resources) {
        var loader = new TagLoader<Holder<T>>(
                id -> registry.getHolder(ResourceKey.create(registry.key(), id)), TagManager.getTagDir(registry.key()));
        Map<ResourceLocation, Collection<Holder<T>>> tags = loader.loadAndBuild(resources);
        registry.bindTags(tags.entrySet().stream().collect(Collectors.toMap(
                e -> TagKey.create(registry.key(), e.getKey()), e -> List.copyOf(e.getValue()))));
    }

    public RandomState randomState(long seed) {
        var settings = generator.generatorSettings().value();
        return RandomState.create(settings, access.lookupOrThrow(Registries.NOISE), seed);
    }

    public ChunkGeneratorStructureState structureState(RandomState random, long seed) {
        return generator.createState(access.lookupOrThrow(Registries.STRUCTURE_SET), random, seed);
    }

    public static StructureManager structureManager(long seed) {
        return new StructureManager(null, new WorldOptions(seed, true, false), null);
    }
}
