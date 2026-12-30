import java.lang.reflect.Method;
import net.minecraft.core.BlockPos;
import net.minecraft.world.level.BlockGetter;
import net.minecraft.world.level.EmptyBlockGetter;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.material.FlowingFluid;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.level.material.Fluids;
import net.minecraft.world.level.pathfinder.PathComputationType;

/** The calls whose signature differs between versions: 1.20.1. */
final class BlockApi {
    private static Method hold;

    static boolean canHoldFluid(BlockState s, Fluid f) throws Exception {
        if (hold == null) {
            hold = FlowingFluid.class.getDeclaredMethod("canHoldFluid", BlockGetter.class, BlockPos.class, BlockState.class, Fluid.class);
            hold.setAccessible(true);
        }
        return (Boolean) hold.invoke(Fluids.FLOWING_WATER, EmptyBlockGetter.INSTANCE, BlockPos.ZERO, s, f);
    }

    static boolean blocksMotion(BlockState s) {
        return s.blocksMotion();
    }

    static int push(BlockState s) {
        return s.getPistonPushReaction().ordinal();
    }

    static int lightBlock(BlockState s) {
        return s.getLightBlock(EmptyBlockGetter.INSTANCE, BlockPos.ZERO);
    }

    static int pathBits(BlockState s) {
        int out = 0;
        for (PathComputationType t : PathComputationType.values()) {
            if (s.isPathfindable(EmptyBlockGetter.INSTANCE, BlockPos.ZERO, t)) out |= 1 << t.ordinal();
        }
        return out;
    }
}
