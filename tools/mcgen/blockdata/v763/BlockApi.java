import java.lang.reflect.Method;
import java.util.List;
import java.util.Map;
import net.minecraft.core.BlockPos;
import net.minecraft.world.item.AxeItem;
import net.minecraft.world.item.HoneycombItem;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ShovelItem;
import net.minecraft.world.level.BlockGetter;
import net.minecraft.world.level.EmptyBlockGetter;
import net.minecraft.world.level.block.ComposterBlock;
import net.minecraft.world.level.block.FlowerPotBlock;
import net.minecraft.world.level.block.WeatheringCopper;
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

    /** Stripped, next copper stage, waxed, shovel path, potted: in the column order of the dump. */
    static List<Map<?, ?>> blockTables() throws Exception {
        return List.of((Map<?, ?>) BlockDump.constant(AxeItem.class, "STRIPPABLES", null),
            (Map<?, ?>) BlockDump.constant(WeatheringCopper.class, "NEXT_BY_BLOCK", null),
            (Map<?, ?>) BlockDump.constant(HoneycombItem.class, "WAXABLES", null),
            (Map<?, ?>) BlockDump.constant(ShovelItem.class, "FLATTENABLES", null),
            (Map<?, ?>) BlockDump.constant(FlowerPotBlock.class, "POTTED_BY_CONTENT", null));
    }

    static float compostChance(Item item) {
        return ComposterBlock.COMPOSTABLES.getFloat(item);
    }
}
