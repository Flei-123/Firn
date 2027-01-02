// SPDX-License-Identifier: MPL-2.0
// Runs vanilla's own Player.moveCloak, PlayerModel and CapeLayer without a world and prints what they produce.
import com.mojang.blaze3d.vertex.PoseStack;
import com.mojang.blaze3d.vertex.VertexConsumer;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.model.PlayerModel;
import net.minecraft.client.model.geom.LayerDefinitions;
import net.minecraft.client.model.geom.ModelLayers;
import net.minecraft.client.player.AbstractClientPlayer;
import net.minecraft.client.renderer.entity.RenderLayerParent;
import net.minecraft.client.renderer.entity.layers.CapeLayer;
import net.minecraft.network.syncher.SynchedEntityData;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EquipmentSlot;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.entity.player.PlayerModelPart;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;
import net.minecraft.world.phys.Vec3;

public class CapeOracle {
    static class Wearer extends AbstractClientPlayer {
        boolean crouching;
        boolean armoured;

        Wearer() { super(null, null); }

        @Override public boolean isCapeLoaded() { return true; }
        @Override public ResourceLocation getCloakTextureLocation() { return new ResourceLocation("cape"); }
        @Override public boolean isInvisible() { return false; }
        @Override public boolean isModelPartShown(PlayerModelPart part) { return true; }
        @Override public boolean isCrouching() { return crouching; }
        @Override public boolean isSpectator() { return false; }
        @Override public ItemStack getItemBySlot(EquipmentSlot slot) {
            return armoured && slot == EquipmentSlot.CHEST ? new ItemStack(Items.IRON_CHESTPLATE) : ItemStack.EMPTY;
        }
    }

    static final class Capture implements VertexConsumer {
        final List<String> vertices = new ArrayList<>();
        private double x, y, z;
        private float u, v;

        public VertexConsumer vertex(double a, double b, double c) { x = a; y = b; z = c; return this; }
        public VertexConsumer color(int r, int g, int b, int a) { return this; }
        public VertexConsumer uv(float a, float b) { u = a; v = b; return this; }
        public VertexConsumer overlayCoords(int a, int b) { return this; }
        public VertexConsumer uv2(int a, int b) { return this; }
        public VertexConsumer normal(float a, float b, float c) { return this; }
        public void endVertex() { vertices.add(x + " " + y + " " + z + " " + u * 64 + " " + v * 32); }
        public void defaultColor(int r, int g, int b, int a) { }
        public void unsetDefaultColor() { }
    }

    static sun.misc.Unsafe unsafe;
    // Bootstrap wraps System.out in the logger, which would prefix every line
    static final java.io.PrintStream OUT = System.out;

    static Field field(Class<?> type, String name) throws Exception {
        for (Class<?> c = type; c != null; c = c.getSuperclass()) {
            for (Field f : c.getDeclaredFields()) {
                if (f.getName().equals(name)) {
                    f.setAccessible(true);
                    return f;
                }
            }
        }
        throw new NoSuchFieldException(name);
    }

    // The constructors need a level, so only the synced data and the position are set up by hand.
    static Wearer wearer() throws Exception {
        Wearer w = (Wearer) unsafe.allocateInstance(Wearer.class);
        field(Entity.class, "entityData").set(w, new SynchedEntityData(w));
        for (String name : new String[] {"DATA_SHARED_FLAGS_ID", "DATA_AIR_SUPPLY_ID", "DATA_CUSTOM_NAME",
                "DATA_CUSTOM_NAME_VISIBLE", "DATA_SILENT", "DATA_NO_GRAVITY", "DATA_POSE", "DATA_TICKS_FROZEN"}) {
            define(w, name);
        }
        Method synced = Player.class.getDeclaredMethod("defineSynchedData");
        synced.setAccessible(true);
        synced.invoke(w);
        place(w, 0, 0, 0);
        return w;
    }

    @SuppressWarnings("unchecked")
    static void define(Entity e, String name) throws Exception {
        var accessor = (net.minecraft.network.syncher.EntityDataAccessor<Object>) field(Entity.class, name).get(null);
        Object value = switch (name) {
            case "DATA_SHARED_FLAGS_ID" -> (Object) (byte) 0;
            case "DATA_AIR_SUPPLY_ID" -> 300;
            case "DATA_CUSTOM_NAME" -> java.util.Optional.empty();
            case "DATA_POSE" -> net.minecraft.world.entity.Pose.STANDING;
            case "DATA_TICKS_FROZEN" -> 0;
            default -> false;
        };
        e.getEntityData().define(accessor, value);
    }

    static void place(Entity e, double x, double y, double z) throws Exception {
        field(Entity.class, "position").set(e, new Vec3(x, y, z));
    }

    // "move id x y z ...": the trailing point after every tick
    static void move(String[] w) throws Exception {
        Wearer e = wearer();
        Method step = Player.class.getDeclaredMethod("moveCloak");
        step.setAccessible(true);
        place(e, number(w, 2), number(w, 3), number(w, 4));
        e.xCloak = e.getX();
        e.yCloak = e.getY();
        e.zCloak = e.getZ();
        for (int at = 5; at + 2 < w.length; at += 3) {
            place(e, number(w, at), number(w, at + 1), number(w, at + 2));
            step.invoke(e);
            OUT.println(w[1] + " " + e.xCloak + " " + e.yCloak + " " + e.zCloak);
        }
    }

    // "draw id crouch armoured partial yaw bob0 bob1 walk0 walk1 pos0[3] pos1[3] cloak0[3] cloak1[3]"
    static void draw(String[] w, CapeLayer layer, PlayerModel<AbstractClientPlayer> model) throws Exception {
        Wearer e = wearer();
        e.crouching = w[2].equals("1");
        e.armoured = w[3].equals("1");
        float partial = (float) number(w, 4);
        e.yBodyRotO = e.yBodyRot = (float) number(w, 5);
        e.oBob = (float) number(w, 6);
        e.bob = (float) number(w, 7);
        e.walkDistO = (float) number(w, 8);
        e.walkDist = (float) number(w, 9);
        e.xo = number(w, 10);
        e.yo = number(w, 11);
        e.zo = number(w, 12);
        place(e, number(w, 13), number(w, 14), number(w, 15));
        e.xCloakO = number(w, 16);
        e.yCloakO = number(w, 17);
        e.zCloakO = number(w, 18);
        e.xCloak = number(w, 19);
        e.yCloak = number(w, 20);
        e.zCloak = number(w, 21);
        model.setupAnim(e, 0, 0, 0, 0, 0);
        Capture capture = new Capture();
        layer.render(new PoseStack(), type -> capture, 0, e, 0, 0, partial, 0, 0, 0);
        for (String vertex : capture.vertices) {
            OUT.println(w[1] + " " + vertex);
        }
    }

    static double number(String[] w, int at) {
        return Double.parseDouble(w[at]);
    }

    public static void main(String[] args) throws Exception {
        net.minecraft.SharedConstants.tryDetectVersion();
        net.minecraft.server.Bootstrap.bootStrap();
        Field the = sun.misc.Unsafe.class.getDeclaredField("theUnsafe");
        the.setAccessible(true);
        unsafe = (sun.misc.Unsafe) the.get(null);
        PlayerModel<AbstractClientPlayer> model = new PlayerModel<>(
                LayerDefinitions.createRoots().get(ModelLayers.PLAYER).bakeRoot(), false);
        CapeLayer layer = new CapeLayer(new RenderLayerParent<AbstractClientPlayer, PlayerModel<AbstractClientPlayer>>() {
            public PlayerModel<AbstractClientPlayer> getModel() { return model; }
            public ResourceLocation getTextureLocation(AbstractClientPlayer p) { return new ResourceLocation("skin"); }
        });
        for (String line : Files.readAllLines(Path.of(args[0]))) {
            if (line.startsWith("move ")) {
                move(line.split(" "));
            } else if (line.startsWith("draw ")) {
                draw(line.split(" "), layer, model);
            }
        }
    }
}
