// SPDX-License-Identifier: MPL-2.0
// Prints the potions and brewing mixes of the 1.20.1 jar for gen_potion_data.sh:
//   P <potion> <effect id>:<ticks>:<amplifier>...
//   M <potion> <ingredient item> <result potion>
//   C <bottle item> <ingredient item> <result item>
import java.io.FileDescriptor;
import java.io.FileOutputStream;
import java.io.PrintStream;
import java.lang.reflect.Field;
import java.util.List;
import net.minecraft.SharedConstants;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.server.Bootstrap;
import net.minecraft.world.effect.MobEffect;
import net.minecraft.world.effect.MobEffectInstance;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.alchemy.Potion;
import net.minecraft.world.item.alchemy.PotionBrewing;
import net.minecraft.world.item.crafting.Ingredient;

public class PotionDump {
    static final PrintStream OUT = new PrintStream(new FileOutputStream(FileDescriptor.out), true);

    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        for (Potion potion : BuiltInRegistries.POTION) {
            StringBuilder line = new StringBuilder("P " + name(potion));
            for (MobEffectInstance e : potion.getEffects())
                line.append(' ').append(MobEffect.getId(e.getEffect())).append(':').append(e.getDuration()).append(':').append(e.getAmplifier());
            OUT.println(line);
        }
        mixes("POTION_MIXES", "M");
        mixes("CONTAINER_MIXES", "C");
    }

    static String name(Object value) {
        if (value instanceof Potion potion) return BuiltInRegistries.POTION.getKey(potion).getPath();
        return BuiltInRegistries.ITEM.getKey((Item) value).getPath();
    }

    static Object read(Object owner, Class<?> type, String field) throws Exception {
        Field f = type.getDeclaredField(field);
        f.setAccessible(true);
        return f.get(owner);
    }

    static void mixes(String list, String kind) throws Exception {
        for (Object mix : (List<?>) read(null, PotionBrewing.class, list)) {
            Object from = read(mix, mix.getClass(), "from");
            Object to = read(mix, mix.getClass(), "to");
            for (ItemStack item : ((Ingredient) read(mix, mix.getClass(), "ingredient")).getItems())
                OUT.println(kind + " " + name(from) + " " + name(item.getItem()) + " " + name(to));
        }
    }
}
