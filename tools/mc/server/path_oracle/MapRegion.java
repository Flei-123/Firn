// SPDX-License-Identifier: MPL-2.0
import net.minecraft.core.BlockPos;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.util.profiling.InactiveProfiler;
import net.minecraft.util.profiling.ProfilerFiller;
import net.minecraft.world.level.BlockGetter;
import net.minecraft.world.level.PathNavigationRegion;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.border.WorldBorder;
import net.minecraft.world.level.material.FluidState;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.shapes.VoxelShape;

/**
 * A block grid posing as the region path finding reads. Instances are made without running a constructor (allocateInstance), so no world is
 * needed; the constructor only exists to satisfy the compiler.
 */
public class MapRegion extends PathNavigationRegion {
    private BlockState[] cells;
    private int sx, sy, sz, base;
    private WorldBorder border;

    private MapRegion() {
        super(null, BlockPos.ZERO, BlockPos.ZERO);
    }

    void setup(BlockState[] cells, int sx, int sy, int sz, int base) {
        this.cells = cells;
        this.sx = sx;
        this.sy = sy;
        this.sz = sz;
        this.base = base;
        this.border = new WorldBorder();
    }

    @Override
    public ProfilerFiller getProfiler() {
        return InactiveProfiler.INSTANCE;
    }

    @Override
    public BlockState getBlockState(BlockPos pos) {
        int x = pos.getX(), y = pos.getY() - base, z = pos.getZ();
        if (x < 0 || y < 0 || z < 0 || x >= sx || y >= sy || z >= sz) return Blocks.AIR.defaultBlockState();
        return cells[(y * sz + z) * sx + x];
    }

    @Override
    public FluidState getFluidState(BlockPos pos) {
        return getBlockState(pos).getFluidState();
    }

    @Override
    public BlockEntity getBlockEntity(BlockPos pos) {
        return null;
    }

    @Override
    public BlockGetter getChunkForCollisions(int x, int z) {
        return this;
    }

    @Override
    public WorldBorder getWorldBorder() {
        return border;
    }

    @Override
    public java.util.List<VoxelShape> getEntityCollisions(net.minecraft.world.entity.Entity entity, AABB box) {
        return java.util.List.of();
    }

    @Override
    public int getMinBuildHeight() {
        return -64;
    }

    @Override
    public int getHeight() {
        return 384;
    }

    /** The level a body asks for its build height. */
    public static class Level extends ServerLevel {
        private Level() {
            super(null, null, null, null, null, null, null, false, 0L, null, false, null);
        }

        @Override
        public int getMinBuildHeight() {
            return -64;
        }
    }
}
