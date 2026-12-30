// SPDX-License-Identifier: MPL-2.0
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.network.syncher.EntityDataAccessor;
import net.minecraft.network.syncher.EntityDataSerializers;
import net.minecraft.network.syncher.SynchedEntityData;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.level.ServerPlayer;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityDimensions;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.EquipmentSlot;
import net.minecraft.world.entity.ai.attributes.Attributes;
import net.minecraft.world.item.Item;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.Pose;
import net.minecraft.world.entity.ai.attributes.Attribute;
import net.minecraft.world.entity.ai.attributes.AttributeSupplier;
import net.minecraft.world.entity.ai.attributes.DefaultAttributes;
import net.minecraft.world.entity.player.Player;
import sun.misc.Unsafe;

/** The calls whose signature differs between versions: 1.20.1. */
final class MobApi {
    static Class<?> typeHolder() {
        return EntityType.class;
    }

    static String nameOf(EntityType<?> type) {
        return BuiltInRegistries.ENTITY_TYPE.getKey(type).getPath();
    }

    // The eye height is a method of the instance; an instance without constructor and world is enough for it.
    static float[] size(EntityType<?> type, Class<?> cls) throws Exception {
        EntityDimensions d = type.getDimensions();
        // Player is abstract; the server's concrete player carries the same eye height.
        Class<?> concrete = cls == Player.class ? ServerPlayer.class : cls;
        float eye = d.height * 0.85F;
        try {
            Object entity = blank(concrete);
            set(entity, "type", type);
            set(entity, "level", blank(ServerLevel.class));
            set(entity, "entityData", new SynchedEntityData((Entity) entity));
            method(concrete, "defineSynchedData").invoke(entity);
            eye = (Float) method(concrete, "getEyeHeight", Pose.class, EntityDimensions.class).invoke(entity, Pose.STANDING, d);
        } catch (Exception e) {
            MobDump.OUT.println("X eye height of " + nameOf(type) + " is the default: " + e + " " + e.getCause());
        }
        return new float[] {d.width, d.height, eye};
    }

    static void set(Object entity, String field, Object value) throws Exception {
        Field f = Entity.class.getDeclaredField(field);
        f.setAccessible(true);
        f.set(entity, value);
    }

    static Object blank(Class<?> cls) throws Exception {
        Field f = Unsafe.class.getDeclaredField("theUnsafe");
        f.setAccessible(true);
        return ((Unsafe) f.get(null)).allocateInstance(cls);
    }

    static Method method(Class<?> cls, String name, Class<?>... args) throws NoSuchMethodException {
        for (Class<?> c = cls; c != null; c = c.getSuperclass()) {
            try {
                Method m = c.getDeclaredMethod(name, args);
                m.setAccessible(true);
                return m;
            } catch (NoSuchMethodException ignored) {
                continue;
            }
        }
        throw new NoSuchMethodException(name);
    }

    @SuppressWarnings("unchecked")
    static void printAttributes(String name, EntityType<?> type) {
        if (!DefaultAttributes.hasSupplier(type)) return;
        AttributeSupplier s = DefaultAttributes.getSupplier((EntityType<? extends LivingEntity>) type);
        for (Attribute a : BuiltInRegistries.ATTRIBUTE) {
            if (!s.hasAttribute(a)) continue;
            String key = BuiltInRegistries.ATTRIBUTE.getKey(a).getPath();
            MobDump.OUT.println("A " + name + " " + key + " " + MobDump.fixed(s.getValue(a)));
        }
    }

    // Main hand attack modifiers: damage adds to the player's 1, speed to 4.
    static void printWeapons() {
        for (Item item : BuiltInRegistries.ITEM) {
            var mods = item.getDefaultAttributeModifiers(EquipmentSlot.MAINHAND);
            double damage = 0, speed = 0;
            for (var m : mods.get(Attributes.ATTACK_DAMAGE)) damage += m.getAmount();
            for (var m : mods.get(Attributes.ATTACK_SPEED)) speed += m.getAmount();
            if (damage == 0 && speed == 0) continue;
            MobDump.OUT.println("W " + BuiltInRegistries.ITEM.getKey(item).getPath() + " " + MobDump.fixed(damage) + " " + MobDump.fixed(speed));
        }
    }

    static void printAccessor(String name, String field, Object value) {
        EntityDataAccessor<?> a = (EntityDataAccessor<?>) value;
        MobDump.OUT.println("M " + name + " " + field + " " + a.getId() + " " + EntityDataSerializers.getSerializedId(a.getSerializer()));
    }
}
