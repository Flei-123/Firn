// SPDX-License-Identifier: MPL-2.0
// Dumps the keyframe animations of a Mojang-named 1.20.1 client jar as text, for gen_anims.py.
//   A <name> <lengthSeconds> <looping>      B <bone> <target>      K seconds x y z catmullrom
// Target: 0 position, 1 rotation, 2 scale.

import java.lang.reflect.Field;
import java.lang.reflect.Modifier;
import net.minecraft.client.animation.AnimationChannel;
import net.minecraft.client.animation.AnimationDefinition;
import net.minecraft.client.animation.Keyframe;

public class DumpAnimations {
    static final java.io.PrintStream out = System.out;

    static int target(AnimationChannel c) {
        if (c.target() == AnimationChannel.Targets.POSITION) return 0;
        return c.target() == AnimationChannel.Targets.ROTATION ? 1 : 2;
    }

    static void dump(String name, AnimationDefinition d) {
        out.println("A " + name + " " + d.lengthInSeconds() + " " + (d.looping() ? 1 : 0));
        new java.util.TreeMap<>(d.boneAnimations()).forEach((bone, channels) -> {
            for (AnimationChannel c : channels) {
                out.println("B " + bone + " " + target(c));
                for (Keyframe k : c.keyframes()) {
                    out.println("K " + k.timestamp() + " " + k.target().x() + " " + k.target().y() + " " + k.target().z()
                            + " " + (k.interpolation() == AnimationChannel.Interpolations.CATMULLROM ? 1 : 0));
                }
            }
        });
    }

    public static void main(String[] args) throws Exception {
        for (String family : new String[] {"Warden", "Frog", "Camel", "Sniffer"}) {
            Class<?> cls = Class.forName("net.minecraft.client.animation.definitions." + family + "Animation");
            for (Field f : cls.getDeclaredFields()) {
                if (Modifier.isStatic(f.getModifiers()) && f.getType() == AnimationDefinition.class) {
                    dump(f.getName(), (AnimationDefinition) f.get(null));
                }
            }
        }
    }
}
