import com.google.gson.JsonElement;
import com.google.gson.JsonParser;
import java.io.IOException;
import java.io.InputStreamReader;
import java.io.Reader;
import java.nio.charset.StandardCharsets;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import net.minecraft.core.BlockPos;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.world.item.HoneycombItem;
import net.minecraft.world.item.Item;
import net.minecraft.world.level.EmptyBlockGetter;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.FlowerPotBlock;
import net.minecraft.world.level.block.LiquidBlockContainer;
import net.minecraft.world.level.block.WeatheringCopper;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.level.pathfinder.PathComputationType;

/** The calls whose signature differs between versions: 26.3. */
final class BlockApi {
    private static Set<String> washedAway;

    // Tags are only bound while a world loads, so the block names come straight from the data pack inside the jar.
    private static void addTag(String tag, Set<String> out) throws IOException {
        String path = "/data/minecraft/tags/block/" + tag + ".json";
        try (Reader in = new InputStreamReader(BlockState.class.getResourceAsStream(path), StandardCharsets.UTF_8)) {
            for (JsonElement e : JsonParser.parseReader(in).getAsJsonObject().getAsJsonArray("values")) {
                String name = e.getAsString().replace("minecraft:", "");
                if (name.startsWith("#")) addTag(name.substring(1), out);
                else out.add(name);
            }
        }
    }

    static boolean canHoldFluid(BlockState s, Fluid f) throws Exception {
        if (s.getBlock() instanceof LiquidBlockContainer c) return c.canPlaceLiquid(null, EmptyBlockGetter.INSTANCE, BlockPos.ZERO, s, f);
        if (washedAway == null) {
            washedAway = new HashSet<>();
            addTag("washed_away_by_fluids", washedAway);
        }
        return washedAway.contains(BuiltInRegistries.BLOCK.getKey(s.getBlock()).getPath());
    }

    // Numbered like the 1.20.1 enum: normal, destroy, block, ignore, push only.
    static int push(BlockState s) {
        return switch (s.getPistonPushReaction()) {
            case PUSH_PULL -> 0;
            case POPPED -> 1;
            case IMMOVEABLE -> 2;
            case IGNORE_ENTITY -> 3;
            case PUSH -> 4;
        };
    }

    static boolean blocksMotion(BlockState s) {
        return !s.is(Blocks.COBWEB) && !s.is(Blocks.BAMBOO_SAPLING) && s.isSolid();
    }

    static int lightBlock(BlockState s) {
        return s.getLightDampening();
    }

    static int pathBits(BlockState s) {
        int out = 0;
        for (PathComputationType t : PathComputationType.values()) {
            if (s.isPathfindable(t)) out |= 1 << t.ordinal();
        }
        return out;
    }

    /** Stripped, next copper stage, waxed, shovel path, potted: in the column order of the dump. */
    static List<Map<?, ?>> blockTables() throws Exception {
        // Stripping, shovel paths and composting moved into item data in this version: those columns stay empty.
        return List.of(Map.of(),
            (Map<?, ?>) BlockDump.constant(WeatheringCopper.class, "NEXT_BY_BLOCK", null),
            (Map<?, ?>) BlockDump.constant(HoneycombItem.class, "WAXABLES", null),
            Map.of(),
            (Map<?, ?>) BlockDump.constant(FlowerPotBlock.class, "POTTED_BY_CONTENT", null));
    }

    static float compostChance(Item item) {
        return -1.0F;
    }
}
