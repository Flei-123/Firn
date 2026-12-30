import java.util.LinkedHashMap;
import java.util.Map;
import net.minecraft.SharedConstants;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.server.Bootstrap;
import net.minecraft.world.level.EmptyBlockGetter;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.LiquidBlockContainer;
import net.minecraft.world.level.block.SupportType;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.material.FlowingFluid;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.level.material.FluidState;
import net.minecraft.world.level.material.Fluids;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.shapes.VoxelShape;

/** Prints the behaviour facts of every block state: "B" lines per block, "S" lines per state, "V" lines per distinct shape. */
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

    static void printBlock(Block block) {
        BlockState d = block.defaultBlockState();
        System.out.println("B " + BuiltInRegistries.BLOCK.getKey(block).getPath() + " " + d.getDestroySpeed(EMPTY, BlockPos.ZERO)
            + " " + block.getExplosionResistance() + " " + block.getFriction() + " " + block.getSpeedFactor() + " " + block.getJumpFactor());
    }

    public static void main(String[] args) throws Exception {
        java.io.PrintStream out = System.out;
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        System.setOut(out);
        for (Block block : BuiltInRegistries.BLOCK) {
            printBlock(block);
            for (BlockState s : block.getStateDefinition().getPossibleStates()) {
                System.out.println("S " + Block.getId(s) + " " + flags(s) + " " + fluid(s) + " " + shapeId(s.getCollisionShape(EMPTY, BlockPos.ZERO))
                    + " " + BlockApi.push(s) + " " + s.getLightEmission() + " " + BlockApi.lightBlock(s)
                    + " " + shapeId(s.getShape(EMPTY, BlockPos.ZERO)) + " " + support(s));
            }
        }
        SHAPES.forEach((k, v) -> System.out.println("V " + v + " " + k));
    }
}
