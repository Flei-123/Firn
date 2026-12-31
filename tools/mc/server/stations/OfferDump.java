// SPDX-License-Identifier: MPL-2.0
// The enchanting table offers of the 1.20.1 jar for offers_run.sh:
//   <item> <seed> <power> then per slot: <cost> <clue> <clue level> (<id> <level>)* |
import java.io.FileDescriptor;
import java.io.FileOutputStream;
import java.io.PrintStream;
import java.util.List;
import net.minecraft.SharedConstants;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.server.Bootstrap;
import net.minecraft.util.RandomSource;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;
import net.minecraft.world.item.enchantment.EnchantmentHelper;
import net.minecraft.world.item.enchantment.EnchantmentInstance;

public class OfferDump {
    static final String[] ITEMS = {"book", "diamond_sword", "iron_pickaxe", "golden_boots", "bow", "crossbow", "trident", "fishing_rod"};

    public static void main(String[] args) {
        PrintStream out = new PrintStream(new FileOutputStream(FileDescriptor.out), true);
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        for (String name : ITEMS) {
            ItemStack stack = new ItemStack(BuiltInRegistries.ITEM.get(new ResourceLocation(name)));
            for (int n = 0; n < 40; n++) out.println(line(name, stack, (n - 20) * 104729 + 7, n % 18));
        }
    }

    static List<EnchantmentInstance> pick(RandomSource random, ItemStack stack, int seed, int slot, int cost) {
        random.setSeed(seed + slot);
        List<EnchantmentInstance> list = EnchantmentHelper.selectEnchantment(random, stack, cost, false);
        if (stack.is(Items.BOOK) && list.size() > 1) list.remove(random.nextInt(list.size()));
        return list;
    }

    static String line(String name, ItemStack stack, int seed, int power) {
        RandomSource random = RandomSource.create();
        random.setSeed(seed);
        int[] costs = new int[3];
        for (int i = 0; i < 3; i++) {
            costs[i] = EnchantmentHelper.getEnchantmentCost(random, i, power, stack);
            if (costs[i] < i + 1) costs[i] = 0;
        }
        StringBuilder s = new StringBuilder(name + " " + seed + " " + power);
        for (int i = 0; i < 3; i++) {
            int clue = -1;
            int level = -1;
            StringBuilder all = new StringBuilder();
            if (costs[i] > 0) {
                List<EnchantmentInstance> list = pick(random, stack, seed, i, costs[i]);
                if (!list.isEmpty()) {
                    EnchantmentInstance hint = list.get(random.nextInt(list.size()));
                    clue = BuiltInRegistries.ENCHANTMENT.getId(hint.enchantment);
                    level = hint.level;
                }
                for (EnchantmentInstance e : list)
                    all.append(' ').append(BuiltInRegistries.ENCHANTMENT.getId(e.enchantment)).append(' ').append(e.level);
            }
            s.append(' ').append(costs[i]).append(' ').append(clue).append(' ').append(level).append(all).append(" |");
        }
        return s.toString();
    }
}
