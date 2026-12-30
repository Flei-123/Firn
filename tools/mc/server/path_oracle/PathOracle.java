// SPDX-License-Identifier: MPL-2.0
import java.io.PrintStream;
import java.io.PrintWriter;
import java.lang.reflect.Field;
import java.util.ArrayDeque;
import java.util.Deque;
import java.util.EnumMap;
import java.util.HashSet;
import java.util.List;
import java.util.Random;
import java.util.Set;
import net.minecraft.SharedConstants;
import net.minecraft.core.BlockPos;
import net.minecraft.core.NonNullList;
import net.minecraft.world.item.ItemStack;
import net.minecraft.network.syncher.EntityDataAccessor;
import net.minecraft.network.syncher.SynchedEntityData;
import net.minecraft.server.Bootstrap;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityDimensions;
import net.minecraft.world.entity.Mob;
import net.minecraft.world.entity.monster.Zombie;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.DoorBlock;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.pathfinder.BlockPathTypes;
import net.minecraft.world.level.pathfinder.Node;
import net.minecraft.world.level.pathfinder.Path;
import net.minecraft.world.level.pathfinder.PathFinder;
import net.minecraft.world.level.pathfinder.WalkNodeEvaluator;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.Vec3;
import sun.misc.Unsafe;

/**
 * Random block grids searched by the real WalkNodeEvaluator and PathFinder.
 * usage: PathOracle <cases> <seed> <cases.txt> <answers.txt>
 */
public class PathOracle {
    static final PrintStream ERR = System.err;
    static final int SX = 20, SY = 9, SZ = 20, BASE = 64;
    static final float[][] BODIES = {{0.9F, 0.9F, 0.6F}, {0.6F, 1.95F, 0.6F}, {1.4F, 0.9F, 0.6F}, {0.4F, 0.7F, 0.6F},
        {0.6F, 2.9F, 1.0F}, {1.4F, 2.7F, 1.0F}};
    static final double RANGE = 16.0;
    static final int FLOOD = 40;

    static Unsafe unsafe() throws Exception {
        Field f = Unsafe.class.getDeclaredField("theUnsafe");
        f.setAccessible(true);
        return (Unsafe) f.get(null);
    }

    static void set(Class<?> owner, Object target, String field, Object value) throws Exception {
        Field f = owner.getDeclaredField(field);
        f.setAccessible(true);
        f.set(target, value);
    }

    // Rare obstacles of every kind the evaluator treats specially, on a mostly walkable floor.
    static BlockState[] palette() {
        return new BlockState[] {Blocks.STONE.defaultBlockState(), Blocks.WATER.defaultBlockState(), Blocks.LAVA.defaultBlockState(),
            Blocks.OAK_FENCE.defaultBlockState(), Blocks.CACTUS.defaultBlockState(), Blocks.STONE_SLAB.defaultBlockState(),
            Blocks.OAK_STAIRS.defaultBlockState(), Blocks.OAK_DOOR.defaultBlockState(),
            Blocks.OAK_DOOR.defaultBlockState().setValue(DoorBlock.OPEN, true), Blocks.IRON_DOOR.defaultBlockState(),
            Blocks.OAK_LEAVES.defaultBlockState(), Blocks.MAGMA_BLOCK.defaultBlockState(), Blocks.RAIL.defaultBlockState(),
            Blocks.COBBLESTONE_WALL.defaultBlockState(), Blocks.OAK_FENCE_GATE.defaultBlockState(), Blocks.OAK_TRAPDOOR.defaultBlockState(),
            Blocks.HONEY_BLOCK.defaultBlockState(), Blocks.SWEET_BERRY_BUSH.defaultBlockState(), Blocks.CAMPFIRE.defaultBlockState(),
            Blocks.WHITE_CARPET.defaultBlockState(), Blocks.SNOW.defaultBlockState(), Blocks.GLASS.defaultBlockState(),
            Blocks.FARMLAND.defaultBlockState(), Blocks.LILY_PAD.defaultBlockState(), Blocks.WITHER_ROSE.defaultBlockState()};
    }

    static BlockState[] grid(Random r) {
        BlockState[] cells = new BlockState[SX * SY * SZ];
        BlockState air = Blocks.AIR.defaultBlockState();
        BlockState[] palette = palette();
        // Three special blocks per map keep the maps different from each other but still walkable.
        BlockState[] chosen = {palette[r.nextInt(palette.length)], palette[r.nextInt(palette.length)], palette[r.nextInt(palette.length)]};
        for (int y = 0; y < SY; y++) {
            for (int z = 0; z < SZ; z++) {
                for (int x = 0; x < SX; x++) {
                    BlockState s = air;
                    int roll = r.nextInt(100);
                    if (y == 0) s = roll < 82 ? palette[0] : roll < 88 ? air : chosen[r.nextInt(3)];
                    else if (y == 1) s = roll < 14 ? palette[0] : roll < 30 ? chosen[r.nextInt(3)] : air;
                    else if (y == 2) s = roll < 6 ? palette[0] : roll < 10 ? chosen[r.nextInt(3)] : air;
                    else if (y < 5) s = roll < 3 ? palette[0] : air;
                    cells[(y * SZ + z) * SX + x] = s;
                }
            }
        }
        return cells;
    }

    static Mob body(MapRegion.Level level, float[] size, double x, double y, double z) throws Exception {
        Zombie mob = (Zombie) unsafe().allocateInstance(Zombie.class);
        set(Entity.class, mob, "level", level);
        // Mob asks its flags for the step height; they have to exist.
        SynchedEntityData data = new SynchedEntityData(mob);
        // The flags the Entity constructor would define.
        Field flags = Entity.class.getDeclaredField("DATA_SHARED_FLAGS_ID");
        flags.setAccessible(true);
        @SuppressWarnings("unchecked")
        EntityDataAccessor<Byte> shared = (EntityDataAccessor<Byte>) flags.get(null);
        data.define(shared, (byte) 0);
        set(Entity.class, mob, "entityData", data);
        java.lang.reflect.Method define = Zombie.class.getDeclaredMethod("defineSynchedData");
        define.setAccessible(true);
        define.invoke(mob);
        set(Entity.class, mob, "position", new Vec3(x, y, z));
        set(Entity.class, mob, "blockPosition", BlockPos.containing(x, y, z));
        set(Entity.class, mob, "dimensions", EntityDimensions.scalable(size[0], size[1]));
        double half = size[0] / 2.0F;
        set(Entity.class, mob, "bb", new AABB(x - half, y, z - half, x + half, y + size[1], z + half));
        set(Entity.class, mob, "onGround", true);
        set(Entity.class, mob, "passengers", com.google.common.collect.ImmutableList.of());
        set(Mob.class, mob, "handItems", NonNullList.withSize(2, ItemStack.EMPTY));
        set(Mob.class, mob, "armorItems", NonNullList.withSize(4, ItemStack.EMPTY));
        set(Entity.class, mob, "maxUpStep", size[2]);
        set(Mob.class, mob, "pathfindingMalus", new EnumMap<BlockPathTypes, Float>(BlockPathTypes.class));
        return mob;
    }

    static String answer(Path path) {
        if (path == null) return "none";
        StringBuilder out = new StringBuilder(path.canReach() ? "reach" : "partial");
        for (int i = 0; i < path.getNodeCount(); i++) {
            Node n = path.getNode(i);
            out.append(' ').append(n.x).append(',').append(n.y).append(',').append(n.z);
        }
        return out.toString();
    }

    // The neighbour lists of the first cells reached from the start: pins a difference to one cell.
    static void flood(WalkNodeEvaluator evaluator, MapRegion region, Mob mob, PrintWriter out, int id) {
        evaluator.prepare(region, mob);
        Deque<Node> queue = new ArrayDeque<>();
        Set<Node> seen = new HashSet<>();
        Node start = evaluator.getStart();
        queue.add(start);
        seen.add(start);
        Node[] next = new Node[32];
        for (int cells = 0; cells < FLOOD && !queue.isEmpty(); cells++) {
            Node at = queue.poll();
            int count = evaluator.getNeighbors(next, at);
            StringBuilder line = new StringBuilder(id + " at " + at.x + "," + at.y + "," + at.z + ":");
            for (int i = 0; i < count; i++) {
                Node n = next[i];
                line.append(' ').append(n.x).append(',').append(n.y).append(',').append(n.z).append(',').append(n.type.ordinal())
                    .append(',').append((int) n.costMalus);
                if (seen.add(n)) queue.add(n);
            }
            out.println(line);
        }
        evaluator.done();
    }

    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        BlockTagLoader.bind();
        int count = Integer.parseInt(args[0]);
        Random r = new Random(Long.parseLong(args[1]));
        MapRegion.Level level = (MapRegion.Level) unsafe().allocateInstance(MapRegion.Level.class);
        try (PrintWriter cases = new PrintWriter(args[2]); PrintWriter answers = new PrintWriter(args[3])) {
            for (int id = 0; id < count; id++) {
                BlockState[] cells = grid(r);
                float[] size = BODIES[r.nextInt(BODIES.length)];
                int sx = 2 + r.nextInt(SX - 4), sz = 2 + r.nextInt(SZ - 4);
                int tx = 1 + r.nextInt(SX - 2), tz = 1 + r.nextInt(SZ - 2);
                int ty = BASE + 1 + r.nextInt(2);
                boolean floats = r.nextBoolean(), opens = r.nextBoolean();
                // The body stands on a cleared pillar of stone.
                for (int dy = 1; dy < SY; dy++)
                    for (int dx = 0; dx <= 1; dx++)
                        for (int dz = 0; dz <= 1; dz++) cells[(dy * SZ + sz + dz) * SX + sx + dx] = Blocks.AIR.defaultBlockState();
                for (int dx = 0; dx <= 1; dx++)
                    for (int dz = 0; dz <= 1; dz++) cells[(sz + dz) * SX + sx + dx] = Blocks.STONE.defaultBlockState();
                double x = sx + 0.5, y = BASE + 1, z = sz + 0.5;
                MapRegion region = (MapRegion) unsafe().allocateInstance(MapRegion.class);
                region.setup(cells, SX, SY, SZ, BASE);
                WalkNodeEvaluator evaluator = new WalkNodeEvaluator();
                evaluator.setCanPassDoors(true);
                evaluator.setCanFloat(floats);
                evaluator.setCanOpenDoors(opens);
                PathFinder finder = new PathFinder(evaluator, (int) Math.floor(RANGE * 16.0));
                Path path = finder.findPath(region, body(level, size, x, y, z), Set.of(new BlockPos(tx, ty, tz)), (float) RANGE, 0, 1.0F);
                cases.println("C " + id + " " + SX + " " + SY + " " + SZ + " " + BASE + " " + (int) (x * 1000) + " " + (int) (y * 1000) + " "
                    + (int) (z * 1000) + " " + Math.round(size[0] * 1000) + " " + Math.round(size[1] * 1000) + " " + Math.round(size[2] * 1000)
                    + " " + tx + " " + ty + " " + tz + " " + (floats ? 1 : 0) + " " + (opens ? 1 : 0));
                StringBuilder ids = new StringBuilder("G");
                for (BlockState s : cells) ids.append(' ').append(Block.getId(s));
                cases.println(ids);
                answers.println(id + " " + answer(path));
                flood(evaluator, region, body(level, size, x, y, z), answers, id);
            }
        }
    }
}
