// SPDX-License-Identifier: MPL-2.0
// Runs vanilla's own model animation code on the cases of anim_cases.txt and prints the resulting part poses:
//   <case> <part> x y z xRot yRot zRot
// Only code that needs no live entity: setupAnim of some models and the keyframe player.

import java.util.Map;
import net.minecraft.client.animation.AnimationDefinition;
import net.minecraft.client.animation.KeyframeAnimations;
import net.minecraft.client.model.EntityModel;
import net.minecraft.client.model.HierarchicalModel;
import net.minecraft.client.model.geom.LayerDefinitions;
import net.minecraft.client.model.geom.ModelLayers;
import net.minecraft.client.model.geom.ModelPart;

public class AnimOracle {
    static final java.io.PrintStream out = System.out;
    static Map<?, ?> roots;

    static ModelPart bake(String layer) throws Exception {
        Object location = ModelLayers.class.getField(layer.toUpperCase()).get(null);
        return ((net.minecraft.client.model.geom.builders.LayerDefinition) roots.get(location)).bakeRoot();
    }

    static void print(String id, String name, ModelPart part) throws Exception {
        out.println(id + " " + name + " " + part.x + " " + part.y + " " + part.z + " " + part.xRot + " " + part.yRot + " "
                + part.zRot);
        for (Map.Entry<?, ?> e : ((Map<?, ?>) DumpModels.get(part, "children")).entrySet()) {
            print(id, (String) e.getKey(), (ModelPart) e.getValue());
        }
    }

    static final class Keyed extends HierarchicalModel<net.minecraft.world.entity.Entity> {
        final ModelPart top;

        Keyed(ModelPart top) {
            this.top = top;
        }

        public ModelPart root() {
            return top;
        }

        public void setupAnim(net.minecraft.world.entity.Entity e, float a, float b, float c, float d, float f) {
        }
    }

    // setup <id> <ModelClass> <layer> swing amount age headYawDeg headPitchDeg
    @SuppressWarnings("unchecked")
    static void setup(String[] f) throws Exception {
        ModelPart root = bake(f[3]);
        Class<?> cls = Class.forName("net.minecraft.client.model." + f[2]);
        EntityModel<net.minecraft.world.entity.Entity> model =
                (EntityModel<net.minecraft.world.entity.Entity>) cls.getConstructor(ModelPart.class).newInstance(root);
        model.setupAnim(null, Float.parseFloat(f[4]), Float.parseFloat(f[5]), Float.parseFloat(f[6]),
                Float.parseFloat(f[7]), Float.parseFloat(f[8]));
        print(f[1], "root", root);
    }

    // keys <id> <Family> <FIELD> <layer> millis
    static void keys(String[] f) throws Exception {
        ModelPart root = bake(f[4]);
        Class<?> cls = Class.forName("net.minecraft.client.animation.definitions." + f[2] + "Animation");
        AnimationDefinition def = (AnimationDefinition) cls.getField(f[3]).get(null);
        KeyframeAnimations.animate(new Keyed(root), def, Long.parseLong(f[5]), 1.0F, new org.joml.Vector3f());
        print(f[1], "root", root);
    }

    public static void main(String[] args) throws Exception {
        net.minecraft.SharedConstants.tryDetectVersion();
        net.minecraft.server.Bootstrap.bootStrap();
        roots = LayerDefinitions.createRoots();
        for (String line : java.nio.file.Files.readAllLines(java.nio.file.Path.of(args[0]))) {
            String[] f = line.trim().split("\\s+");
            if (f[0].equals("setup")) setup(f);
            if (f[0].equals("keys")) keys(f);
        }
        dyes();
    }

    // dye <id> <rgb> of the texture tint of every dye colour
    static void dyes() {
        for (int i = 0; i < 16; i++) {
            float[] c = net.minecraft.world.item.DyeColor.byId(i).getTextureDiffuseColors();
            int rgb = (Math.round(c[0] * 255) << 16) | (Math.round(c[1] * 255) << 8) | Math.round(c[2] * 255);
            out.println("dye " + i + " " + rgb);
        }
    }
}
