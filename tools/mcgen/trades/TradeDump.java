// SPDX-License-Identifier: MPL-2.0
import java.io.PrintStream;
import java.lang.reflect.Field;
import java.util.Map;
import net.minecraft.SharedConstants;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.server.Bootstrap;
import net.minecraft.world.entity.npc.VillagerProfession;
import net.minecraft.world.entity.npc.VillagerTrades;
import net.minecraft.world.entity.npc.VillagerType;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.ItemLike;

/**
 * Prints the trade tables of the server classes: "T <profession> <level> <code> <args>" lines. The code letter says which
 * ItemListing class made the line (see lib/mc/server/mob/trade/trade_roll.fi).
 */
public class TradeDump {
    static final PrintStream OUT = System.out;

    static Object get(Object o, String field) throws Exception {
        Field f = o.getClass().getDeclaredField(field);
        f.setAccessible(true);
        return f.get(o);
    }

    static String item(Object o) {
        Object it = o instanceof ItemStack s ? s.getItem() : ((ItemLike) o).asItem();
        return BuiltInRegistries.ITEM.getKey((net.minecraft.world.item.Item) it).getPath();
    }

    // Price multipliers are 0.05 or 0.2; kept as hundredths.
    static long hundredths(Object mult) {
        return Math.round(((Float) mult) * 100.0);
    }

    static String line(Object l) throws Exception {
        switch (l.getClass().getSimpleName()) {
            case "EmeraldForItems":
                return "S " + item(get(l, "item")) + " " + get(l, "cost") + " " + get(l, "maxUses") + " " + get(l, "villagerXp")
                    + " " + hundredths(get(l, "priceMultiplier"));
            case "ItemsForEmeralds":
                return "B " + item(get(l, "itemStack")) + " " + get(l, "emeraldCost") + " " + get(l, "numberOfItems") + " "
                    + get(l, "maxUses") + " " + get(l, "villagerXp") + " " + hundredths(get(l, "priceMultiplier"));
            case "ItemsAndEmeraldsToItems":
                return "P " + item(get(l, "fromItem")) + " " + get(l, "fromCount") + " " + get(l, "emeraldCost") + " "
                    + item(get(l, "toItem")) + " " + get(l, "toCount") + " " + get(l, "maxUses") + " " + get(l, "villagerXp") + " "
                    + hundredths(get(l, "priceMultiplier"));
            case "EmeraldsForVillagerTypeItem": {
                Map<?, ?> trades = (Map<?, ?>) get(l, "trades");
                StringBuilder b = new StringBuilder("T " + get(l, "cost") + " " + get(l, "maxUses") + " " + get(l, "villagerXp"));
                for (VillagerType t : BuiltInRegistries.VILLAGER_TYPE) b.append(' ').append(item(trades.get(t)));
                return b.toString();
            }
            case "SuspiciousStewForEmerald":
                return "U " + BuiltInRegistries.MOB_EFFECT.getKey((net.minecraft.world.effect.MobEffect) get(l, "effect")).getPath()
                    + " " + get(l, "duration") + " " + get(l, "xp");
            case "TippedArrowForItemsAndEmeralds":
                return "A " + item(get(l, "fromItem")) + " " + get(l, "fromCount") + " " + get(l, "emeraldCost") + " "
                    + item(get(l, "toItem")) + " " + get(l, "toCount") + " " + get(l, "maxUses") + " " + get(l, "villagerXp");
            case "EnchantedItemForEmeralds":
                return "E " + item(get(l, "itemStack")) + " " + get(l, "baseEmeraldCost") + " " + get(l, "maxUses") + " "
                    + get(l, "villagerXp") + " " + hundredths(get(l, "priceMultiplier"));
            case "EnchantBookForEmeralds":
                return "K " + get(l, "villagerXp");
            case "DyedArmorForEmeralds":
                return "D " + item(get(l, "item")) + " " + get(l, "value") + " " + get(l, "maxUses") + " " + get(l, "villagerXp");
            case "TreasureMapForEmeralds":
                return "M " + get(l, "emeraldCost") + " " + get(l, "maxUses") + " " + get(l, "villagerXp");
            default:
                throw new IllegalStateException("unknown listing " + l.getClass().getName());
        }
    }

    static void table(String name, Map<Integer, VillagerTrades.ItemListing[]> levels) throws Exception {
        for (int level = 1; level <= 5; level++) {
            VillagerTrades.ItemListing[] list = levels.get(level);
            if (list == null) continue;
            for (VillagerTrades.ItemListing l : list) OUT.println("T " + name + " " + level + " " + line(l));
        }
    }

    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        for (VillagerProfession p : BuiltInRegistries.VILLAGER_PROFESSION) {
            String name = BuiltInRegistries.VILLAGER_PROFESSION.getKey(p).getPath();
            OUT.println("P " + name);
            if (VillagerTrades.TRADES.containsKey(p)) table(name, VillagerTrades.TRADES.get(p));
        }
        table("wandering_trader", VillagerTrades.WANDERING_TRADER_TRADES);
        for (VillagerType t : BuiltInRegistries.VILLAGER_TYPE) OUT.println("V " + t);
    }
}
