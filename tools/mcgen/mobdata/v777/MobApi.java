// SPDX-License-Identifier: MPL-2.0
import net.minecraft.core.Holder;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.network.syncher.EntityDataAccessor;
import net.minecraft.network.syncher.EntityDataSerializers;
import net.minecraft.world.entity.EntityDimensions;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.EntityTypes;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.ai.attributes.Attribute;
import net.minecraft.world.entity.ai.attributes.AttributeSupplier;
import net.minecraft.world.entity.ai.attributes.DefaultAttributes;

/** The calls whose signature differs between versions: 26.3. */
final class MobApi {
    static Class<?> typeHolder() {
        return EntityTypes.class;
    }

    static String nameOf(EntityType<?> type) {
        return BuiltInRegistries.ENTITY_TYPE.getKey(type).getPath();
    }

    static float[] size(EntityType<?> type, Class<?> cls) {
        EntityDimensions d = type.getDimensions();
        return new float[] {d.width(), d.height(), d.eyeHeight()};
    }

    @SuppressWarnings("unchecked")
    static void printAttributes(String name, EntityType<?> type) {
        if (!DefaultAttributes.hasSupplier(type)) return;
        AttributeSupplier s = DefaultAttributes.getSupplier((EntityType<? extends LivingEntity>) type);
        for (Attribute a : BuiltInRegistries.ATTRIBUTE) {
            Holder<Attribute> h = BuiltInRegistries.ATTRIBUTE.wrapAsHolder(a);
            if (!s.hasAttribute(h)) continue;
            String key = BuiltInRegistries.ATTRIBUTE.getKey(a).getPath();
            MobDump.OUT.println("A " + name + " " + key + " " + MobDump.fixed(s.getValue(h)));
        }
    }

    // Item components are only bound with the data packs loaded; gen.sh takes the weapons from the data generator's report instead.
    static void printWeapons() {}

    static void printAccessor(String name, String field, Object value) {
        EntityDataAccessor<?> a = (EntityDataAccessor<?>) value;
        MobDump.OUT.println("M " + name + " " + field + " " + a.id() + " " + EntityDataSerializers.getSerializedId(a.serializer()));
    }
}
