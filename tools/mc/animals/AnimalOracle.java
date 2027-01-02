// SPDX-License-Identifier: MPL-2.0
// Runs vanilla's models and renderers on the cases of cases.txt and prints
//   <case> <part> x y z xRot yRot zRot visible     for every model part, and
//   <case> posture <3x3 rotation, row major> <translation>   for what setupRotations adds.

import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.HashMap;
import java.util.Map;
import java.util.Optional;
import com.mojang.blaze3d.vertex.PoseStack;
import net.minecraft.client.model.geom.LayerDefinitions;
import net.minecraft.client.model.geom.ModelLayers;
import net.minecraft.client.model.geom.ModelPart;
import net.minecraft.client.model.geom.builders.LayerDefinition;
import net.minecraft.network.syncher.EntityDataAccessor;
import net.minecraft.network.syncher.SynchedEntityData;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;

public class AnimalOracle {
    static final java.io.PrintStream out = System.out; // taken before the bootstrap redirects it
    static sun.misc.Unsafe unsafe;
    static Map<?, ?> roots;

    // Vanilla asks the level for these; the cases say what the answer is.
    public static class TestAxolotl extends net.minecraft.world.entity.animal.axolotl.Axolotl {
        boolean water;

        public TestAxolotl() {
            super(EntityType.AXOLOTL, null);
        }

        @Override
        public boolean isInWaterOrBubble() {
            return water;
        }
    }

    public static class TestPanda extends net.minecraft.world.entity.animal.Panda {
        boolean thunder, young;

        public TestPanda() {
            super(EntityType.PANDA, null);
        }

        @Override
        public boolean isScared() {
            return thunder && isWorried();
        }

        @Override
        public boolean isBaby() {
            return young;
        }

        @Override
        public boolean isFullyFrozen() {
            return false;
        }
    }

    public static class TestFox extends net.minecraft.world.entity.animal.Fox {
        public TestFox() {
            super(EntityType.FOX, null);
        }

        @Override
        public boolean isFullyFrozen() {
            return false;
        }
    }

    public static class TestVindicator extends net.minecraft.world.entity.monster.Vindicator {
        ItemStack held;

        public TestVindicator() {
            super(EntityType.VINDICATOR, null);
        }

        @Override
        public IllagerArmPose getArmPose() {
            return IllagerArmPose.ATTACKING;
        }

        @Override
        public ItemStack getMainHandItem() {
            return held;
        }

        @Override
        public net.minecraft.world.entity.HumanoidArm getMainArm() {
            return net.minecraft.world.entity.HumanoidArm.RIGHT;
        }
    }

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

    static void set(Object o, String name, Object value) throws Exception {
        field(o.getClass(), name).set(o, value);
    }

    static Method method(Class<?> type, String name, int args) throws Exception {
        for (Class<?> c = type; c != null; c = c.getSuperclass()) {
            for (Method m : c.getDeclaredMethods()) {
                if (m.getName().equals(name) && m.getParameterCount() == args && !m.isBridge()) {
                    m.setAccessible(true);
                    return m;
                }
            }
        }
        throw new NoSuchMethodException(name);
    }

    @SuppressWarnings("unchecked")
    static <T> void define(Entity e, String accessor, T value) throws Exception {
        e.getEntityData().define((EntityDataAccessor<T>) field(Entity.class, accessor).get(null), value);
    }

    @SuppressWarnings("unchecked")
    static <T> void sync(Entity e, String accessor, T value) throws Exception {
        e.getEntityData().set((EntityDataAccessor<T>) field(e.getClass(), accessor).get(null), value);
    }

    // The constructors need a level, so only the synced data is set up by hand.
    static <T extends Entity> T create(Class<T> type) throws Exception {
        T e = type.cast(unsafe.allocateInstance(type));
        field(Entity.class, "entityData").set(e, new SynchedEntityData(e));
        define(e, "DATA_SHARED_FLAGS_ID", (byte) 0);
        define(e, "DATA_AIR_SUPPLY_ID", 300);
        define(e, "DATA_CUSTOM_NAME", Optional.<net.minecraft.network.chat.Component>empty());
        define(e, "DATA_CUSTOM_NAME_VISIBLE", false);
        define(e, "DATA_SILENT", false);
        define(e, "DATA_NO_GRAVITY", false);
        define(e, "DATA_POSE", net.minecraft.world.entity.Pose.STANDING);
        define(e, "DATA_TICKS_FROZEN", 0);
        method(type, "defineSynchedData", 0).invoke(e);
        return e;
    }

    static ModelPart bake(String layer) throws Exception {
        Object location = ModelLayers.class.getField(layer.toUpperCase()).get(null);
        return ((LayerDefinition) roots.get(location)).bakeRoot();
    }

    static Object model(String name, String layer, ModelPart[] root) throws Exception {
        root[0] = bake(layer);
        return Class.forName("net.minecraft.client.model." + name).getConstructor(ModelPart.class).newInstance(root[0]);
    }

    static void print(String id, String name, ModelPart part) throws Exception {
        out.println(id + " " + name + " " + part.x + " " + part.y + " " + part.z + " " + part.xRot + " "
                + part.yRot + " " + part.zRot + " " + (part.visible ? 1 : 0));
        Field children = field(ModelPart.class, "children");
        for (Map.Entry<?, ?> e : ((Map<?, ?>) children.get(part)).entrySet()) {
            print(id, (String) e.getKey(), (ModelPart) e.getValue());
        }
    }

    static void posture(String id, String renderer, Entity e, float age) throws Exception {
        Class<?> type = Class.forName("net.minecraft.client.renderer.entity." + renderer);
        PoseStack stack = new PoseStack();
        // body yaw 180 makes the base turn of LivingEntityRenderer the identity
        method(type, "setupRotations", 5).invoke(unsafe.allocateInstance(type), e, stack, age, 180.0F, 0.0F);
        org.joml.Matrix4f m = stack.last().pose();
        out.println(id + " posture " + m.m00() + " " + m.m10() + " " + m.m20() + " " + m.m01() + " " + m.m11()
                + " " + m.m21() + " " + m.m02() + " " + m.m12() + " " + m.m22() + " " + m.m30() + " " + m.m31() + " "
                + m.m32());
    }

    static final class Case {
        final String[] w;

        Case(String line) {
            w = line.split(" ");
        }

        int whole(int at) {
            return Integer.parseInt(w[at]);
        }

        float real(int at) {
            return whole(at) / 1000.0F;
        }

        int p(int i) {
            return whole(12 + i);
        }

        float q(int i) {
            return real(12 + i);
        }
    }

    static void common(Entity e, Case c) throws Exception {
        e.setXRot(c.real(11));
        e.xRotO = c.real(11);
        set(e, "onGround", c.whole(4) == 1);
        e.tickCount = c.whole(9);
    }

    static void pose(Case c, Object model, Entity e, float age) throws Exception {
        float swing = c.real(7), amount = c.real(8), yaw = c.real(10), pitch = c.real(11);
        method(model.getClass(), "prepareMobModel", 4).invoke(model, e, swing, amount, 0.0F);
        method(model.getClass(), "setupAnim", 6).invoke(model, e, swing, amount, age, yaw, pitch);
    }

    static void axolotl(Case c) throws Exception {
        TestAxolotl e = create(TestAxolotl.class);
        common(e, c);
        e.water = c.whole(5) == 1;
        sync(e, "DATA_PLAYING_DEAD", c.whole(2) == 1);
        set(e, "modelRotationValues", new HashMap<>());
        ModelPart[] root = new ModelPart[1];
        for (int frame = 0; frame < c.whole(6); frame++) {
            // a fresh model each frame, as the client restores the angles from the entity
            pose(c, model("AxolotlModel", "axolotl", root), e, c.whole(9) + frame);
        }
        print(c.w[1], "root", root[0]);
    }

    static void panda(Case c) throws Exception {
        TestPanda e = create(TestPanda.class);
        common(e, c);
        e.young = c.whole(3) == 1;
        e.thunder = c.p(4) == 1;
        sync(e, "DATA_ID_FLAGS", (byte) c.whole(2));
        sync(e, "UNHAPPY_COUNTER", c.p(0));
        sync(e, "SNEEZE_COUNTER", c.p(1));
        sync(e, "EAT_COUNTER", c.p(2));
        sync(e, "MAIN_GENE_ID", (byte) c.p(3));
        sync(e, "HIDDEN_GENE_ID", (byte) c.p(3));
        for (String[] ramp : new String[][] {{"sitAmount", "5"}, {"onBackAmount", "6"}, {"rollAmount", "7"}}) {
            float v = c.q(Integer.parseInt(ramp[1]));
            set(e, ramp[0], v);
            set(e, ramp[0] + "O", v);
        }
        e.rollCounter = c.p(8);
        ModelPart[] root = new ModelPart[1];
        Object model = model("PandaModel", "panda", root);
        set(model, "young", e.young);
        pose(c, model, e, c.whole(9));
        print(c.w[1], "root", root[0]);
        posture(c.w[1], "PandaRenderer", e, c.whole(9));
    }

    static void fox(Case c) throws Exception {
        TestFox e = create(TestFox.class);
        common(e, c);
        sync(e, "DATA_FLAGS_ID", (byte) c.whole(2));
        set(e, "crouchAmount", c.q(0));
        set(e, "crouchAmountO", c.q(0));
        set(e, "interestedAngle", c.q(1));
        set(e, "interestedAngleO", c.q(1));
        ModelPart[] root = new ModelPart[1];
        Object model = model("FoxModel", "fox", root);
        set(model, "young", c.whole(3) == 1);
        for (int frame = 0; frame < c.whole(6); frame++) {
            pose(c, model, e, c.whole(9));
        }
        print(c.w[1], "root", root[0]);
        posture(c.w[1], "FoxRenderer", e, c.whole(9));
    }

    static void parrot(Case c) throws Exception {
        net.minecraft.world.entity.animal.Parrot e = create(net.minecraft.world.entity.animal.Parrot.class);
        common(e, c);
        sync(e, "DATA_FLAGS_ID", (byte) c.whole(2));
        set(e, "partyParrot", c.p(0) == 1);
        float bob = (net.minecraft.util.Mth.sin(c.q(1)) + 1.0F) * c.q(2);
        ModelPart[] root = new ModelPart[1];
        pose(c, model("ParrotModel", "parrot", root), e, bob);
        print(c.w[1], "root", root[0]);
    }

    static void illager(Case c) throws Exception {
        TestVindicator e = create(TestVindicator.class);
        common(e, c);
        e.held = c.p(0) == 1 ? new ItemStack(Items.IRON_AXE) : ItemStack.EMPTY;
        ModelPart[] root = new ModelPart[1];
        Object model = model("IllagerModel", c.w[0], root);
        set(model, "attackTime", c.q(1));
        pose(c, model, e, c.whole(9));
        print(c.w[1], "root", root[0]);
    }

    public static void main(String[] args) throws Exception {
        net.minecraft.SharedConstants.tryDetectVersion();
        net.minecraft.server.Bootstrap.bootStrap();
        Field the = sun.misc.Unsafe.class.getDeclaredField("theUnsafe");
        the.setAccessible(true);
        unsafe = (sun.misc.Unsafe) the.get(null);
        roots = LayerDefinitions.createRoots();
        for (String line : Files.readAllLines(Path.of(args[0]))) {
            if (line.startsWith("#") || line.isBlank()) {
                continue;
            }
            Case c = new Case(line);
            switch (c.w[0]) {
                case "axolotl" -> axolotl(c);
                case "panda" -> panda(c);
                case "fox" -> fox(c);
                case "parrot" -> parrot(c);
                default -> illager(c);
            }
        }
    }
}
