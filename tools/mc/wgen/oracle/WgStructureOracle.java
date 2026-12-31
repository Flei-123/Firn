import java.io.PrintStream;
import net.minecraft.SharedConstants;
import net.minecraft.core.HolderLookup;
import net.minecraft.core.registries.Registries;
import net.minecraft.data.registries.VanillaRegistries;
import net.minecraft.server.Bootstrap;
import net.minecraft.world.level.biome.Biomes;
import net.minecraft.world.level.biome.FixedBiomeSource;
import net.minecraft.world.level.chunk.ChunkGeneratorStructureState;
import net.minecraft.world.level.levelgen.NoiseGeneratorSettings;
import net.minecraft.world.level.levelgen.RandomState;
import net.minecraft.world.level.levelgen.structure.placement.RandomSpreadStructurePlacement;
import net.minecraft.world.level.levelgen.structure.placement.StructurePlacement;

/** usage: WgStructureOracle &lt;out&gt; &lt;range&gt; &lt;seed&gt;... -- same line format as structure_probe.fi. */
public class WgStructureOracle {
    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        HolderLookup.Provider prov = VanillaRegistries.createLookup();
        var sets = prov.lookupOrThrow(Registries.STRUCTURE_SET);
        var biomes = new FixedBiomeSource(prov.lookupOrThrow(Registries.BIOME).getOrThrow(Biomes.PLAINS));
        int range = Integer.parseInt(args[1]);
        var sorted = sets.listElements().sorted(java.util.Comparator.comparing(h -> h.key().location().getPath())).toList();
        try (PrintStream out = new PrintStream(args[0])) {
            for (int a = 2; a < args.length; a++) {
                long seed = Long.parseLong(args[a]);
                RandomState random = RandomState.create(prov.asGetterLookup(), NoiseGeneratorSettings.OVERWORLD, seed);
                var state = ChunkGeneratorStructureState.createForNormal(random, seed, biomes, sets);
                for (var set : sorted) {
                    StructurePlacement placement = set.value().placement();
                    if (!(placement instanceof RandomSpreadStructurePlacement)) continue;
                    for (int x = -range; x < range; x++) {
                        for (int z = -range; z < range; z++) {
                            if (placement.isStructureChunk(state, x, z)) {
                                out.println(set.key().location().getPath() + " " + seed + " " + x + " " + z);
                            }
                        }
                    }
                }
            }
        }
    }
}
