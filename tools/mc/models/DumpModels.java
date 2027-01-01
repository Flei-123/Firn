// SPDX-License-Identifier: MPL-2.0
// Dumps the geometry of every entity model layer of a Mojang-named 1.20.1 client jar as text, for gen_models.py.
//   L <layer> <texW> <texH>      P <id> <parent> <name> x y z rx ry rz
//   C u v ox oy oz w h d gx gy gz mirror

import java.lang.reflect.Field;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;

public class DumpModels {
    static int nextId;
    // Bootstrap wraps System.out into the game logger, so keep the real stream.
    static final java.io.PrintStream out = System.out;

    static Object get(Object o, String name) throws Exception {
        for (Class<?> c = o.getClass(); c != null; c = c.getSuperclass()) {
            try {
                Field f = c.getDeclaredField(name);
                f.setAccessible(true);
                return f.get(o);
            } catch (NoSuchFieldException ignored) {
            }
        }
        throw new NoSuchFieldException(o.getClass() + "." + name);
    }

    static float num(Object o, String name) throws Exception {
        return ((Number) get(o, name)).floatValue();
    }

    static String vec(Object v) throws Exception {
        return num(v, "x") + " " + num(v, "y") + " " + num(v, "z");
    }

    static void part(Object def, String name, int parent) throws Exception {
        int id = nextId++;
        Object p = get(def, "partPose");
        out.println("P " + id + " " + parent + " " + name + " " + num(p, "x") + " " + num(p, "y") + " " + num(p, "z")
                + " " + num(p, "xRot") + " " + num(p, "yRot") + " " + num(p, "zRot"));
        for (Object c : (List<?>) get(def, "cubes")) {
            Object uv = get(c, "texCoord");
            Object g = get(c, "grow");
            out.println("C " + num(uv, "u") + " " + num(uv, "v") + " " + vec(get(c, "origin")) + " "
                    + vec(get(c, "dimensions")) + " " + num(g, "growX") + " " + num(g, "growY") + " " + num(g, "growZ")
                    + " " + (((Boolean) get(c, "mirror")) ? 1 : 0));
        }
        Map<?, ?> children = (Map<?, ?>) get(def, "children");
        TreeMap<String, Object> sorted = new TreeMap<>();
        for (Map.Entry<?, ?> e : children.entrySet()) sorted.put((String) e.getKey(), e.getValue());
        for (Map.Entry<String, Object> e : sorted.entrySet()) part(e.getValue(), e.getKey(), id);
    }

    public static void main(String[] args) throws Exception {
        net.minecraft.SharedConstants.tryDetectVersion();
        net.minecraft.server.Bootstrap.bootStrap();
        Map<?, ?> roots = (Map<?, ?>) net.minecraft.client.model.geom.LayerDefinitions.createRoots();
        TreeMap<String, Object> sorted = new TreeMap<>();
        for (Map.Entry<?, ?> e : roots.entrySet()) {
            Object loc = e.getKey();
            String path = get(get(loc, "model"), "path") + "#" + get(loc, "layer");
            sorted.put(path, e.getValue());
        }
        for (Map.Entry<String, Object> e : sorted.entrySet()) {
            Object mat = get(e.getValue(), "material");
            out.println("L " + e.getKey() + " " + (int) num(mat, "xTexSize") + " " + (int) num(mat, "yTexSize"));
            nextId = 0;
            part(get(get(e.getValue(), "mesh"), "root"), "root", -1);
        }
    }
}
