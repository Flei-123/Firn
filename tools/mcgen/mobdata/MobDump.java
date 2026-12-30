// SPDX-License-Identifier: MPL-2.0
import java.io.PrintStream;
import java.lang.reflect.Field;
import java.lang.reflect.Modifier;
import java.lang.reflect.ParameterizedType;
import java.lang.reflect.Type;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.SharedConstants;
import net.minecraft.server.Bootstrap;
import net.minecraft.world.entity.EntityType;

/** Prints the facts of every entity type: "E" type lines, "A" default attributes, "M" synced data accessors. */
public class MobDump {
    // Bootstrap replaces System.out with its logger, which would decorate every line.
    static final PrintStream OUT = System.out;

    static long fixed(double v) {
        return Math.round(v * 10000.0);
    }

    static Class<?> classOf(Field f) {
        Type t = f.getGenericType();
        if (!(t instanceof ParameterizedType p)) return null;
        Type arg = p.getActualTypeArguments()[0];
        return arg instanceof Class<?> c ? c : null;
    }

    static void accessors(String name, Class<?> cls) throws Exception {
        List<Class<?>> chain = new ArrayList<>();
        for (Class<?> c = cls; c != null && c != Object.class; c = c.getSuperclass()) chain.add(0, c);
        // Ids are handed out in class initialisation order, so the superclasses have to run first.
        for (Class<?> c : chain) Class.forName(c.getName(), true, c.getClassLoader());
        for (Class<?> c : chain) {
            for (Field f : c.getDeclaredFields()) {
                if (!Modifier.isStatic(f.getModifiers()) || !f.getType().getSimpleName().equals("EntityDataAccessor")) continue;
                f.setAccessible(true);
                MobApi.printAccessor(name, f.getName(), f.get(null));
            }
        }
    }

    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        for (Field f : MobApi.typeHolder().getDeclaredFields()) {
            if (!Modifier.isStatic(f.getModifiers()) || f.getType() != EntityType.class) continue;
            f.setAccessible(true);
            EntityType<?> type = (EntityType<?>) f.get(null);
            Class<?> cls = classOf(f);
            if (cls == null) continue;
            String name = MobApi.nameOf(type);
            float[] size = MobApi.size(type, cls);
            OUT.println("E " + name + " " + type.getCategory().getName() + " " + fixed(size[0]) + " " + fixed(size[1]) + " "
                + fixed(size[2]) + " " + type.clientTrackingRange() + " " + type.updateInterval() + " "
                + (type.trackDeltas() ? 1 : 0) + " " + (type.fireImmune() ? 1 : 0));
            MobApi.printAttributes(name, type);
            accessors(name, cls);
        }
        MobApi.printWeapons();
    }
}
