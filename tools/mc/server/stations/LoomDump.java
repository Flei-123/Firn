// SPDX-License-Identifier: MPL-2.0
// Prints the banner patterns a loom offers in the 1.20.1 jar for gen_loom_data.sh, in the order of the data tags:
//   N <pattern hash>...            offered without a pattern item
//   I <pattern item> <hash>...     offered with that item
import java.io.FileDescriptor;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.PrintStream;
import java.nio.charset.StandardCharsets;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import net.minecraft.SharedConstants;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.server.Bootstrap;
import net.minecraft.world.item.BannerPatternItem;
import net.minecraft.world.item.Item;

public class LoomDump {
    static final PrintStream OUT = new PrintStream(new FileOutputStream(FileDescriptor.out), true);
    static final Pattern ENTRY = Pattern.compile("\"minecraft:([a-z_]+)\"");

    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        OUT.println("N" + hashes("no_item_required"));
        for (Item item : BuiltInRegistries.ITEM) {
            if (item instanceof BannerPatternItem pattern)
                OUT.println("I " + BuiltInRegistries.ITEM.getKey(item).getPath() + hashes(pattern.getBannerPattern().location().getPath()));
        }
    }

    // The tags are not bound without a loaded datapack, so they are read from the jar's own data.
    static String hashes(String tag) throws Exception {
        String file = "/data/minecraft/tags/banner_pattern/" + tag + ".json";
        try (InputStream in = LoomDump.class.getResourceAsStream(file)) {
            Matcher m = ENTRY.matcher(new String(in.readAllBytes(), StandardCharsets.UTF_8));
            StringBuilder out = new StringBuilder();
            while (m.find())
                out.append(' ').append(BuiltInRegistries.BANNER_PATTERN.get(new ResourceLocation("minecraft", m.group(1))).getHashname());
            return out.toString();
        }
    }
}
