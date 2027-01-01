package net.minecraft.world.level.levelgen;

import java.io.PrintWriter;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import java.util.function.Predicate;
import net.minecraft.SharedConstants;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.ListTag;
import net.minecraft.nbt.NbtIo;
import net.minecraft.nbt.NbtUtils;
import net.minecraft.nbt.Tag;
import net.minecraft.server.Bootstrap;
import net.minecraft.world.level.EmptyBlockGetter;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.Rotation;
import net.minecraft.world.level.block.SnowLayerBlock;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.block.state.properties.BlockStateProperties;
import net.minecraft.world.level.block.state.properties.Property;

/**
 * usage: WgBlockFlags &lt;out.json&gt; &lt;structures dir&gt; -- the block properties the generator needs, per block
 * name, plus every state of the structure templates whose properties differ from its block's default.
 */
public class WgBlockFlags {
    private static final Map<String, Predicate<BlockState>> FLAGS = new LinkedHashMap<>();
    static {
        FLAGS.put("solid", s -> s.isSolid());
        FLAGS.put("full_cube", s -> !s.getBlock().hasDynamicShape() && s.isCollisionShapeFullBlock(EmptyBlockGetter.INSTANCE, BlockPos.ZERO));
        FLAGS.put("sturdy_up", s -> sturdy(s, Direction.UP));
        FLAGS.put("sturdy_down", s -> sturdy(s, Direction.DOWN));
        FLAGS.put("sturdy_side", s -> sturdy(s, Direction.NORTH) && sturdy(s, Direction.EAST)
                && sturdy(s, Direction.SOUTH) && sturdy(s, Direction.WEST));
        FLAGS.put("replaceable", s -> s.canBeReplaced());
        FLAGS.put("solid_render", s -> s.isSolidRender(EmptyBlockGetter.INSTANCE, BlockPos.ZERO));
        FLAGS.put("blocks_motion", s -> s.blocksMotion());
        // Snow also rests on a stack of eight layers, which is not a full face.
        FLAGS.put("holds_snow", s -> Block.isFaceFull(s.getCollisionShape(EmptyBlockGetter.INSTANCE, BlockPos.ZERO), Direction.UP)
                || s.is(Blocks.SNOW) && s.getValue(SnowLayerBlock.LAYERS) == 8);
    }

    private static boolean sturdy(BlockState s, Direction face) {
        return s.isFaceSturdy(EmptyBlockGetter.INSTANCE, BlockPos.ZERO, face);
    }

    /** The state text of lib/mc/gen/structure/st_text.fi: sorted properties, implicit defaults left out. */
    private static String text(BlockState s) {
        String name = BuiltInRegistries.BLOCK.getKey(s.getBlock()).getPath();
        var props = new TreeMap<String, String>();
        for (var e : s.getValues().entrySet()) props.put(e.getKey().getName(), valueName(e.getKey(), e.getValue()));
        if (name.equals("water") || name.equals("lava")) props.remove("level", "0");
        if (name.equals("grass_block") || name.equals("podzol") || name.equals("mycelium")) props.remove("snowy", "false");
        if (props.isEmpty()) return name;
        var joined = new ArrayList<String>();
        props.forEach((k, v) -> joined.add(k + "=" + v));
        return name + "[" + String.join(",", joined) + "]";
    }

    @SuppressWarnings("unchecked")
    private static <T extends Comparable<T>> String valueName(Property<T> property, Comparable<?> value) {
        return property.getName((T) value);
    }

    private static Map<String, BlockState> templateStates(Path structures) throws Exception {
        var found = new TreeMap<String, BlockState>();
        try (var files = Files.walk(structures)) {
            for (Path file : files.filter(f -> f.toString().endsWith(".nbt")).sorted().toList()) {
                CompoundTag root = NbtIo.readCompressed(file.toFile());
                ListTag palette = root.getList("palette", Tag.TAG_COMPOUND);
                for (Tag variants : root.getList("palettes", Tag.TAG_LIST)) palette.addAll((ListTag) variants);
                for (int i = 0; i < palette.size(); i++) {
                    addVariants(found, NbtUtils.readBlockState(BuiltInRegistries.BLOCK.asLookup(), palette.getCompound(i)));
                }
            }
        }
        return found;
    }

    /** A template state can be placed rotated and waterlogged. */
    private static void addVariants(Map<String, BlockState> found, BlockState state) {
        for (Rotation rotation : Rotation.values()) {
            BlockState turned = state.rotate(rotation);
            found.put(text(turned), turned);
            if (turned.hasProperty(BlockStateProperties.WATERLOGGED)) {
                BlockState wet = turned.setValue(BlockStateProperties.WATERLOGGED, true);
                found.put(text(wet), wet);
            }
        }
    }

    private static boolean differs(BlockState state) {
        BlockState base = state.getBlock().defaultBlockState();
        return FLAGS.values().stream().anyMatch(flag -> flag.test(state) != flag.test(base));
    }

    private static void emit(PrintWriter out, String key, List<String> names, boolean last) {
        out.println("  \"" + key + "\": [");
        for (int i = 0; i < names.size(); i++) out.println("    \"" + names.get(i) + "\"" + (i + 1 < names.size() ? "," : ""));
        out.println(last ? "  ]" : "  ],");
    }

    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        var entries = new TreeMap<String, BlockState>();
        for (Block b : BuiltInRegistries.BLOCK) {
            entries.put(BuiltInRegistries.BLOCK.getKey(b).getPath(), b.defaultBlockState());
        }
        templateStates(Path.of(args[1])).forEach((name, state) -> {
            if (differs(state)) entries.put(name, state);
        });
        try (PrintWriter out = new PrintWriter(args[0])) {
            out.println("{");
            emit(out, "all", List.copyOf(entries.keySet()), false);
            int left = FLAGS.size();
            for (var flag : FLAGS.entrySet()) {
                var names = entries.entrySet().stream().filter(e -> flag.getValue().test(e.getValue()))
                        .map(Map.Entry::getKey).toList();
                emit(out, flag.getKey(), names, --left == 0);
            }
            out.println("}");
        }
    }
}
