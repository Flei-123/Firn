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
import net.minecraft.world.level.chunk.ChunkGeneratorStructureState;
import net.minecraft.world.level.levelgen.NoiseBasedChunkGenerator;
import net.minecraft.world.level.levelgen.NoiseGeneratorSettings;
import net.minecraft.world.level.levelgen.RandomState;
import net.minecraft.world.level.levelgen.WorldOptions;
import net.minecraft.world.level.levelgen.structure.templatesystem.StructureTemplateManager;
import net.minecraft.world.level.storage.LevelStorageSource;

/** The vanilla 1.20.1 overworld as the server builds it: registries loaded from the data pack, tags bound. */
final class WgVanilla {
    final RegistryAccess.Frozen access;
    final NoiseBasedChunkGenerator generator;
    final StructureTemplateManager templates;
    final LevelHeightAccessor height = LevelHeightAccessor.create(-64, 384);

    WgVanilla() throws Exception {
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
        var settings = access.registryOrThrow(Registries.NOISE_SETTINGS).getHolderOrThrow(NoiseGeneratorSettings.OVERWORLD);
        var preset = access.registryOrThrow(Registries.MULTI_NOISE_BIOME_SOURCE_PARAMETER_LIST)
                .getHolderOrThrow(MultiNoiseBiomeSourceParameterLists.OVERWORLD);
        generator = new NoiseBasedChunkGenerator(MultiNoiseBiomeSource.createFromPreset(preset), settings);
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

    RandomState randomState(long seed) {
        var settings = generator.generatorSettings().value();
        return RandomState.create(settings, access.lookupOrThrow(Registries.NOISE), seed);
    }

    ChunkGeneratorStructureState structureState(RandomState random, long seed) {
        return generator.createState(access.lookupOrThrow(Registries.STRUCTURE_SET), random, seed);
    }

    static StructureManager structureManager(long seed) {
        return new StructureManager(null, new WorldOptions(seed, true, false), null);
    }
}
