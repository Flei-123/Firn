// SPDX-License-Identifier: MPL-2.0
// Runs vanilla's own BodyRotationControl / LivingEntity.tickHeadTurn over cases.txt on entities made without a level and
// prints "<case> <tick> <body> <head>" in millidegrees. Transcribed from vanilla (no callable method): the head lerp of
// LivingEntity.aiStep and the wanted body direction of LivingEntity.tick.

import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.file.Files;
import java.nio.file.Path;
import net.minecraft.util.Mth;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.Mob;
import net.minecraft.world.entity.ai.control.BodyRotationControl;
import net.minecraft.world.phys.Vec3;

public class FacingOracle {
    static sun.misc.Unsafe unsafe;
    static final java.io.PrintStream out = System.out; // bootstrap redirects System.out into its logger
    static LivingEntity entity;
    static Object control;
    static String id;
    static int tick, headSteps;
    static float headTarget;
    static double x, z;

    static Field field(Class<?> type, String name) throws Exception {
        for (Class<?> c = type; c != null; c = c.getSuperclass()) {
            try {
                Field f = c.getDeclaredField(name);
                f.setAccessible(true);
                return f;
            } catch (NoSuchFieldException e) {
                // inherited: look in the parent
            }
        }
        throw new NoSuchFieldException(name);
    }

    static Method method(Class<?> type, String name, Class<?>... args) throws Exception {
        for (Class<?> c = type; c != null; c = c.getSuperclass()) {
            try {
                Method m = c.getDeclaredMethod(name, args);
                m.setAccessible(true);
                return m;
            } catch (NoSuchMethodException e) {
                // inherited: look in the parent
            }
        }
        throw new NoSuchMethodException(name);
    }

    static Class<?> entityClass(String name) throws Exception {
        String base = "net.minecraft.world.entity.";
        String path = switch (name) {
            case "player" -> "net.minecraft.server.level.ServerPlayer";
            case "zombie" -> base + "monster.Zombie";
            case "phantom" -> base + "monster.Phantom";
            case "shulker" -> base + "monster.Shulker";
            case "ravager" -> base + "monster.Ravager";
            case "dolphin" -> base + "animal.Dolphin";
            case "frog" -> base + "animal.frog.Frog";
            case "goat" -> base + "animal.goat.Goat";
            case "camel" -> base + "animal.camel.Camel";
            case "sniffer" -> base + "animal.sniffer.Sniffer";
            case "axolotl" -> base + "animal.axolotl.Axolotl";
            default -> throw new IllegalArgumentException(name);
        };
        return Class.forName(path);
    }

    static void start(String caseId, String name) throws Exception {
        id = caseId;
        tick = 0;
        headSteps = 0;
        x = 0;
        z = 0;
        entity = (LivingEntity) unsafe.allocateInstance(entityClass(name));
        field(entity.getClass(), "position").set(entity, Vec3.ZERO);
        field(entity.getClass(), "passengers").set(entity, com.google.common.collect.ImmutableList.of());
        control = null;
        if (name.equals("camel")) {
            // the camel's own control only adds the sitting check
            control = new BodyRotationControl((Mob) entity);
        } else if (entity instanceof Mob) {
            control = method(entity.getClass(), "createBodyControl").invoke(entity);
        }
    }

    static void run(String[] w) throws Exception {
        int ticks = Integer.parseInt(w[1]);
        float yaw = Float.parseFloat(w[2]);
        float head = Float.parseFloat(w[3]);
        double dx = Integer.parseInt(w[4]) / 1000.0;
        double dz = Integer.parseInt(w[5]) / 1000.0;
        boolean carries = w[6].equals("1");
        boolean attacking = w[7].equals("1");
        if (tick == 0) {
            entity.yBodyRot = head;
            entity.yHeadRot = head;
            headTarget = head;
        }
        if (head != headTarget) {
            headTarget = head;
            headSteps = 3;
        }
        Object rider = unsafe.allocateInstance(entityClass("zombie"));
        field(entity.getClass(), "passengers").set(entity,
                carries ? com.google.common.collect.ImmutableList.of(rider) : com.google.common.collect.ImmutableList.of());
        field(entity.getClass(), "yRot").set(entity, yaw);
        for (int i = 0; i < ticks; i++) {
            entity.xo = x;
            entity.zo = z;
            x += dx;
            z += dz;
            field(entity.getClass(), "position").set(entity, new Vec3(x, 0, z));
            if (headSteps > 0) {
                entity.yHeadRot += Mth.wrapDegrees(headTarget - entity.yHeadRot) / headSteps;
                headSteps--;
            }
            if (control != null) {
                method(control.getClass(), "clientTick").invoke(control);
            } else {
                livingTick(yaw, dx, dz, attacking);
            }
            tick++;
            out.println(id + " " + tick + " " + milli(entity.yBodyRot) + " " + milli(entity.yHeadRot));
        }
    }

    static void livingTick(float yaw, double dx, double dz, boolean attacking) throws Exception {
        float wanted = entity.yBodyRot;
        if ((float) (dx * dx + dz * dz) > 0.0025000002F) {
            float course = (float) Mth.atan2(dz, dx) * (180.0F / (float) Math.PI) - 90.0F;
            float off = Mth.abs(Mth.wrapDegrees(yaw) - course);
            wanted = 95.0F < off && off < 265.0F ? course - 180.0F : course;
        }
        if (attacking) {
            wanted = yaw;
        }
        method(LivingEntity.class, "tickHeadTurn", float.class, float.class).invoke(entity, wanted, 0.0F);
    }

    static long milli(float degrees) {
        return Math.round(Mth.wrapDegrees(degrees) * 1000.0);
    }

    public static void main(String[] args) throws Exception {
        net.minecraft.SharedConstants.tryDetectVersion();
        net.minecraft.server.Bootstrap.bootStrap();
        Field the = sun.misc.Unsafe.class.getDeclaredField("theUnsafe");
        the.setAccessible(true);
        unsafe = (sun.misc.Unsafe) the.get(null);
        for (String line : Files.readAllLines(Path.of(args[0]))) {
            String[] w = line.trim().split("\\s+");
            if (w[0].equals("case")) {
                start(w[1], w[2]);
            } else if (w[0].equals("run")) {
                run(w);
            }
        }
    }
}
