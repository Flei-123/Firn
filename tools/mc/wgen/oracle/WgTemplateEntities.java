package net.minecraft.world.level.levelgen;

import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.List;
import net.minecraft.core.BlockPos;
import net.minecraft.nbt.Tag;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.block.Mirror;
import net.minecraft.world.level.block.Rotation;
import net.minecraft.world.level.levelgen.structure.pools.ListPoolElement;
import net.minecraft.world.level.levelgen.structure.pools.SinglePoolElement;
import net.minecraft.world.level.levelgen.structure.pools.StructurePoolElement;
import net.minecraft.world.level.levelgen.structure.templatesystem.StructureTemplate;

/** The template entities a pool element places into one chunk, in the line format of village_probe.fi. */
final class WgTemplateEntities {
    private WgTemplateEntities() {}

    static void add(WgVanilla vanilla, StructurePoolElement element, BlockPos position, Rotation rotation,
            ChunkPos chunk, List<String> out) throws Exception {
        if (element instanceof ListPoolElement list) {
            Field parts = ListPoolElement.class.getDeclaredField("elements");
            parts.setAccessible(true);
            for (Object part : (List<?>) parts.get(list)) {
                add(vanilla, (StructurePoolElement) part, position, rotation, chunk, out);
            }
            return;
        }
        if (!(element instanceof SinglePoolElement single)) return;
        Method load = SinglePoolElement.class.getDeclaredMethod("getTemplate",
                net.minecraft.world.level.levelgen.structure.templatesystem.StructureTemplateManager.class);
        load.setAccessible(true);
        Field entities = StructureTemplate.class.getDeclaredField("entityInfoList");
        entities.setAccessible(true);
        for (Object each : (List<?>) entities.get(load.invoke(single, vanilla.templates))) {
            var info = (StructureTemplate.StructureEntityInfo) each;
            BlockPos cell = StructureTemplate.transform(info.blockPos, Mirror.NONE, rotation, BlockPos.ZERO).offset(position);
            if (cell.getX() >> 4 != chunk.x || cell.getZ() >> 4 != chunk.z) continue;
            var at = StructureTemplate.transform(info.pos, Mirror.NONE, rotation, BlockPos.ZERO)
                    .add(position.getX(), position.getY(), position.getZ());
            float yaw = info.nbt.getList("Rotation", Tag.TAG_FLOAT).getFloat(0) + 90 * rotation.ordinal();
            out.add(milli(at.x) + " " + milli(at.y) + " " + milli(at.z) + " " + milli(yaw) + " " + new ResourceLocation(info.nbt.getString("id")).getPath());
        }
    }

    private static long milli(double v) {
        return v < 0 ? (long) (v * 1000 - 0.5) : (long) (v * 1000 + 0.5);
    }
}
