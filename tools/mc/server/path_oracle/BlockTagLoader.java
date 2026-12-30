// SPDX-License-Identifier: MPL-2.0
import com.google.gson.JsonElement;
import com.google.gson.JsonParser;
import java.io.IOException;
import java.io.InputStreamReader;
import java.io.Reader;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import net.minecraft.core.Holder;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.core.registries.Registries;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.tags.FluidTags;
import net.minecraft.tags.TagKey;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.level.material.Fluids;

/** Binds the block and fluid tags path finding asks for; the game only binds them while a world loads. */
final class BlockTagLoader {
    private static final String[] TAGS = {"fences", "walls", "trapdoors", "fire", "doors", "wooden_doors", "climbable", "rails", "leaves",
        "campfires"};

    private static void read(String tag, List<Holder<Block>> out) throws IOException {
        String path = "/data/minecraft/tags/blocks/" + tag + ".json";
        try (Reader in = new InputStreamReader(Block.class.getResourceAsStream(path), StandardCharsets.UTF_8)) {
            for (JsonElement e : JsonParser.parseReader(in).getAsJsonObject().getAsJsonArray("values")) {
                String name = e.getAsString();
                if (name.startsWith("#")) read(name.substring(name.indexOf(':') + 1), out);
                else out.add(BuiltInRegistries.BLOCK.getHolderOrThrow(
                    net.minecraft.resources.ResourceKey.create(Registries.BLOCK, new ResourceLocation(name))));
            }
        }
    }

    static void bind() throws IOException {
        Map<TagKey<Block>, List<Holder<Block>>> tags = new HashMap<>();
        for (String tag : TAGS) {
            List<Holder<Block>> blocks = new ArrayList<>();
            read(tag, blocks);
            tags.put(TagKey.create(Registries.BLOCK, new ResourceLocation(tag)), blocks);
        }
        BuiltInRegistries.BLOCK.bindTags(tags);
        Map<TagKey<Fluid>, List<Holder<Fluid>>> fluids = new HashMap<>();
        fluids.put(FluidTags.WATER, List.of(holder(Fluids.WATER), holder(Fluids.FLOWING_WATER)));
        fluids.put(FluidTags.LAVA, List.of(holder(Fluids.LAVA), holder(Fluids.FLOWING_LAVA)));
        BuiltInRegistries.FLUID.bindTags(fluids);
    }

    private static Holder<Fluid> holder(Fluid fluid) {
        return BuiltInRegistries.FLUID.wrapAsHolder(fluid);
    }
}
