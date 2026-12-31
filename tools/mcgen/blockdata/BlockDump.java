import it.unimi.dsi.fastutil.objects.Object2IntMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.function.Supplier;
import net.minecraft.SharedConstants;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.server.Bootstrap;
import net.minecraft.world.item.BlockItem;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.StandingAndWallBlockItem;
import net.minecraft.world.level.EmptyBlockGetter;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.FireBlock;
import net.minecraft.world.level.block.LiquidBlockContainer;
import net.minecraft.world.level.block.SupportType;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.material.FlowingFluid;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.level.material.FluidState;
import net.minecraft.world.level.material.Fluids;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.shapes.VoxelShape;

/** Prints the behaviour facts of every block state: "I" lines per item, "B" lines per block, "S" lines per state, "V" lines per shape. */
public class BlockDump {
    static final EmptyBlockGetter EMPTY = EmptyBlockGetter.INSTANCE;
    static final Map<String, Integer> SHAPES = new LinkedHashMap<>();

    static int shapeId(VoxelShape shape) {
        StringBuilder b = new StringBuilder();
        for (AABB a : shape.toAabbs()) {
            if (b.length() > 0) b.append(';');
            b.append(a.minX).append(',').append(a.minY).append(',').append(a.minZ).append(',');
            b.append(a.maxX).append(',').append(a.maxY).append(',').append(a.maxZ);
        }
        return SHAPES.computeIfAbsent(b.toString(), k -> SHAPES.size());
    }

    static int bit(boolean v, int i) {
        return v ? 1 << i : 0;
    }

    static boolean holds(BlockState s, Fluid f) throws Exception {
        return BlockApi.canHoldFluid(s, f);
    }

    static int flags(BlockState s) throws Exception {
        return bit(BlockApi.blocksMotion(s), 0)
            | bit(s.isSolid(), 1)
            | bit(s.canBeReplaced(), 2)
            | bit(s.isRandomlyTicking(), 3)
            | bit(s.getBlock() instanceof LiquidBlockContainer, 4)
            | bit(holds(s, Fluids.FLOWING_WATER), 5)
            | bit(holds(s, Fluids.FLOWING_LAVA), 6)
            | bit(s.isAir(), 7)
            | bit(s.requiresCorrectToolForDrops(), 8)
            | bit(s.ignitedByLava(), 9)
            | bit(s.isRedstoneConductor(EMPTY, BlockPos.ZERO), 10)
            | bit(s.isSuffocating(EMPTY, BlockPos.ZERO), 11)
            | bit(s.canOcclude(), 12)
            | bit(s.hasBlockEntity(), 13)
            | bit(s.isSignalSource(), 14)
            | bit(holds(s, Fluids.WATER), 15);
    }

    // Six faces (Direction order) for each of FULL, CENTER, RIGID, then the three path types.
    static int support(BlockState s) {
        int out = BlockApi.pathBits(s) << 18;
        for (SupportType t : SupportType.values()) {
            for (Direction d : Direction.values()) {
                out |= bit(s.isFaceSturdy(EMPTY, BlockPos.ZERO, d, t), t.ordinal() * 6 + d.ordinal());
            }
        }
        return out;
    }

    static int fluid(BlockState s) {
        FluidState f = s.getFluidState();
        if (f.isEmpty()) return 0;
        int kind = f.getType().isSame(Fluids.WATER) ? 1 : 2;
        boolean falling = f.hasProperty(FlowingFluid.FALLING) && f.getValue(FlowingFluid.FALLING);
        return kind | (f.getAmount() << 2) | bit(falling, 6) | bit(f.isSource(), 7);
    }

    // Tables of the game that are private: looked up by name so a renamed field fails the dump instead of emptying a column.
    static Object constant(Class<?> owner, String name, Object holder) throws Exception {
        java.lang.reflect.Field f = owner.getDeclaredField(name);
        f.setAccessible(true);
        Object v = f.get(holder);
        return v instanceof Supplier<?> s ? s.get() : v;
    }

    static String hierarchy(Class<?> c, Class<?> root) {
        StringBuilder b = new StringBuilder();
        for (; c != null && c != root; c = c.getSuperclass()) {
            if (!c.getSimpleName().isEmpty()) b.append(c.getSimpleName()).append(':');
        }
        return b.append(root.getSimpleName()).toString();
    }

    // Registry id + 1, 0 = nothing.
    static int blockRef(Object block) {
        if (block instanceof BlockState s) block = s.getBlock();
        return block == null ? 0 : BuiltInRegistries.BLOCK.getId((Block) block) + 1;
    }

    static void printBlock(Block block, List<Map<?, ?>> tables) throws Exception {
        BlockState d = block.defaultBlockState();
        StringBuilder line = new StringBuilder("B " + BuiltInRegistries.BLOCK.getKey(block).getPath() + " " + d.getDestroySpeed(EMPTY, BlockPos.ZERO)
            + " " + block.getExplosionResistance() + " " + block.getFriction() + " " + block.getSpeedFactor() + " " + block.getJumpFactor()
            + " " + hierarchy(block.getClass(), Block.class));
        for (String odds : new String[] {"igniteOdds", "burnOdds"}) {
            line.append(' ').append(((Object2IntMap<?>) constant(FireBlock.class, odds, Blocks.FIRE)).getInt(block));
        }
        for (Map<?, ?> table : tables) line.append(' ').append(blockRef(table.get(block)));
        line.append(' ').append(d.instrument().ordinal());
        System.out.println(line);
    }

    // "I id block wallBlock hierarchy compostChance"
    static void printItem(Item item) throws Exception {
        Block block = item instanceof BlockItem b ? b.getBlock() : null;
        Object wall = item instanceof StandingAndWallBlockItem w ? constant(StandingAndWallBlockItem.class, "wallBlock", w) : null;
        System.out.println("I " + BuiltInRegistries.ITEM.getId(item) + " " + blockRef(block) + " " + blockRef(wall) + " "
            + hierarchy(item.getClass(), Item.class) + " " + BlockApi.compostChance(item));
    }

    public static void main(String[] args) throws Exception {
        java.io.PrintStream out = System.out;
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        System.setOut(out);
        List<Map<?, ?>> tables = BlockApi.blockTables();
        for (Item item : BuiltInRegistries.ITEM) printItem(item);
        for (Block block : BuiltInRegistries.BLOCK) {
            printBlock(block, tables);
            for (BlockState s : block.getStateDefinition().getPossibleStates()) {
                System.out.println("S " + Block.getId(s) + " " + flags(s) + " " + fluid(s) + " " + shapeId(s.getCollisionShape(EMPTY, BlockPos.ZERO))
                    + " " + BlockApi.push(s) + " " + s.getLightEmission() + " " + BlockApi.lightBlock(s)
                    + " " + shapeId(s.getShape(EMPTY, BlockPos.ZERO)) + " " + support(s));
            }
        }
        SHAPES.forEach((k, v) -> System.out.println("V " + v + " " + k));
    }
}
