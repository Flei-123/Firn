// SPDX-License-Identifier: MPL-2.0
// Prints the enchantment facts of the 1.20.1 jar for gen_enchant_data.sh:
//   E <name> <weight> <max> <flags 1=treasure 2=curse 4=discoverable> <incompatible mask> <min costs> <max costs>
//   I <item> <enchantability> <enchanting table mask> <anvil mask>
//   R <item> <repair item>...
import java.io.FileDescriptor;
import java.io.FileOutputStream;
import java.io.InputStreamReader;
import java.io.PrintStream;
import java.util.ArrayList;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Set;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import net.minecraft.SharedConstants;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.server.Bootstrap;
import net.minecraft.world.item.ArmorItem;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;
import net.minecraft.world.item.TieredItem;
import net.minecraft.world.item.crafting.Ingredient;
import net.minecraft.world.item.enchantment.Enchantment;

public class EnchantDump {
    // Bootstrap replaces System.out with the game log.
    static final PrintStream OUT = new PrintStream(new FileOutputStream(FileDescriptor.out), true);

    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        List<Enchantment> all = new ArrayList<>();
        BuiltInRegistries.ENCHANTMENT.forEach(all::add);
        for (Enchantment e : all) enchantment(all, e);
        for (Item item : BuiltInRegistries.ITEM) item(all, item);
        for (Item item : BuiltInRegistries.ITEM) repair(item);
    }

    static String name(Item item) {
        return BuiltInRegistries.ITEM.getKey(item).getPath();
    }

    static void enchantment(List<Enchantment> all, Enchantment e) {
        long mask = 0;
        for (int i = 0; i < all.size(); i++) if (all.get(i) != e && !e.isCompatibleWith(all.get(i))) mask |= 1L << i;
        int flags = (e.isTreasureOnly() ? 1 : 0) | (e.isCurse() ? 2 : 0) | (e.isDiscoverable() ? 4 : 0);
        StringBuilder min = new StringBuilder();
        StringBuilder max = new StringBuilder();
        for (int level = 1; level <= e.getMaxLevel(); level++) {
            min.append(level > 1 ? "," : "").append(e.getMinCost(level));
            max.append(level > 1 ? "," : "").append(e.getMaxCost(level));
        }
        OUT.println("E " + BuiltInRegistries.ENCHANTMENT.getKey(e).getPath() + " " + e.getRarity().getWeight() + " "
            + e.getMaxLevel() + " " + flags + " " + mask + " " + min + " " + max);
    }

    static void item(List<Enchantment> all, Item item) {
        long table = 0;
        long anvil = 0;
        ItemStack stack = new ItemStack(item);
        for (int i = 0; i < all.size(); i++) {
            if (all.get(i).category.canEnchant(item)) table |= 1L << i;
            if (all.get(i).canEnchant(stack)) anvil |= 1L << i;
        }
        if (table != 0 || anvil != 0 || item.getEnchantmentValue() != 0)
            OUT.println("I " + name(item) + " " + item.getEnchantmentValue() + " " + table + " " + anvil);
    }

    static void tagMembers(String tag, Set<String> out) throws Exception {
        var in = EnchantDump.class.getResourceAsStream("/data/minecraft/tags/items/" + tag.substring(tag.indexOf(':') + 1) + ".json");
        for (JsonElement v : JsonParser.parseReader(new InputStreamReader(in)).getAsJsonObject().getAsJsonArray("values")) {
            String id = v.isJsonObject() ? v.getAsJsonObject().get("id").getAsString() : v.getAsString();
            if (id.startsWith("#")) tagMembers(id.substring(1), out);
            else out.add(id.substring(id.indexOf(':') + 1));
        }
    }

    static void ingredient(Ingredient ingredient, Set<String> out) throws Exception {
        JsonElement json = ingredient.toJson();
        for (JsonElement e : json.isJsonArray() ? json.getAsJsonArray().asList() : List.of(json)) {
            JsonObject o = e.getAsJsonObject();
            if (o.has("tag")) tagMembers(o.get("tag").getAsString(), out);
            else out.add(o.get("item").getAsString().substring("minecraft:".length()));
        }
    }

    static void repair(Item item) throws Exception {
        Set<String> out = new LinkedHashSet<>();
        if (item instanceof TieredItem tiered) ingredient(tiered.getTier().getRepairIngredient(), out);
        else if (item instanceof ArmorItem armor) ingredient(armor.getMaterial().getRepairIngredient(), out);
        else if (item == Items.SHIELD) tagMembers("planks", out);
        else for (Item other : BuiltInRegistries.ITEM)
            if (item.isValidRepairItem(new ItemStack(item), new ItemStack(other))) out.add(name(other));
        if (!out.isEmpty()) OUT.println("R " + name(item) + " " + String.join(" ", out));
    }
}
