# SPDX-License-Identifier: MPL-2.0
"""What gen_models.py draws per entity type: model layers of the client, textures, renderer scale, animation fixes.

A layer is (model layer of LayerDefinitions, texture below textures/entity, flags). Scales are the ones of the renderer
classes. Names are matched against the part names of the model.
"""

EMISSIVE = 4
TRANSLUCENT = 8
OVERLAY = 16

# Layer rules of lib/mc/entity_models/decor.fi. A layer with a rule lists its textures in the order the rule counts.
(PIG_SADDLE, STRIDER_SADDLE, HORSE_ARMOR, WOLF_COLLAR, CAT_COLLAR, VILLAGER_TYPE, VILLAGER_PROFESSION, VILLAGER_LEVEL,
 ZOMBIE_TYPE, ZOMBIE_PROFESSION, ZOMBIE_LEVEL, LLAMA_CARPET, TRADER_CARPET, SHEEP_WOOL) = range(1, 15)

VILLAGER_TYPES = ("desert", "jungle", "plains", "savanna", "snow", "swamp", "taiga")
PROFESSIONS = ("armorer", "butcher", "cartographer", "cleric", "farmer", "fisherman", "fletcher", "leatherworker",
               "librarian", "mason", "nitwit", "shepherd", "toolsmith", "weaponsmith")
LEVELS = ("stone", "iron", "gold", "emerald", "diamond")
DYES = ("white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray", "light_gray", "cyan", "purple",
        "blue", "brown", "green", "red", "black")


def clothes(layer, folder, first_rule):
    lists = ([folder + "/type/" + t for t in VILLAGER_TYPES], [folder + "/profession/" + p for p in PROFESSIONS],
             [folder + "/profession_level/" + l for l in LEVELS])
    return tuple((layer, textures, 0, first_rule + i) for i, textures in enumerate(lists))


HORSE_ARMOR_LAYER = ("horse_armor", ["horse/armor/horse_armor_" + n for n in ("leather", "iron", "gold", "diamond")], 0,
                     HORSE_ARMOR)
CARPETS = ["llama/decor/" + c for c in DYES]

HUMANOID = "humanoid"  # wears armour
ZOMBIE_ARMS = "zombie_arms"
SIZE_SCALE = "size_scale"  # metadata index 16 scales the whole mob (slimes, phantom)

# Parts the renderer only shows in a state the client does not model (saddled, chested, baby legs, capes).
HIDDEN = ("baby", "cloak", "deadmau")


def mob(layers, scale=1.0, flags=(), hide=(), rot=None, repeat=None):
    return {"layers": layers, "scale": scale, "flags": flags, "hide": HIDDEN + tuple(hide), "rot": rot or {},
            "repeat": repeat or {}}


def one(layer, texture, **kw):
    return mob([(layer, texture, 0)], **kw)


def humanoid(layer, texture, scale=1.0, zombie=False, extra=()):
    flags = (HUMANOID, ZOMBIE_ARMS) if zombie else (HUMANOID,)
    return mob([(layer, texture, 0)] + list(extra), scale=scale, flags=flags)


# SpiderModel turns the legs in setupAnim, the layer itself is flat.
def spider_legs():
    quarter, eighth, wide = 0.7853982, 0.3926991, 0.58119464
    pose = (("hind", quarter, -quarter), ("middle_hind", eighth, -wide), ("middle_front", -eighth, -wide),
            ("front", -quarter, -quarter))
    out = {}
    for name, ry, rz in pose:
        out["right_%s_leg" % name] = (0.0, ry, rz)
        out["left_%s_leg" % name] = (0.0, -ry, -rz)
    return out


def spider(texture, scale=1.0):
    return mob([("spider", texture, 0), ("spider", "spider_eyes", EMISSIVE)], scale=scale, rot=spider_legs())


# EnderDragonRenderer repeats the neck and tail segment; (count, start, step) in model pixels, drawn straight.
DRAGON_REPEAT = {"head": (1, (0, 20, -62), (0, 0, 0)), "neck": (5, (0, 20, -12), (0, 0, -10)), "tail": (12, (0, 10, 60), (0, 0, 10))}

WOLF_ROT = {"tail": (0.6283185, 0.0, 0.0)}

MOBS = {
    "zombie": humanoid("zombie", "zombie/zombie", zombie=True),
    "husk": humanoid("husk", "zombie/husk", 1.0625, zombie=True),
    "drowned": humanoid("drowned", "zombie/drowned", zombie=True,
                        extra=[("drowned#outer", "zombie/drowned_outer_layer", 0)]),
    "giant": humanoid("giant", "zombie/zombie", 6.0, zombie=True),
    "zombie_villager": humanoid("zombie_villager", "zombie_villager/zombie_villager", zombie=True,
                                extra=clothes("zombie_villager", "zombie_villager", ZOMBIE_TYPE)),
    "zombified_piglin": humanoid("zombified_piglin", "piglin/zombified_piglin", zombie=True),
    "skeleton": humanoid("skeleton", "skeleton/skeleton"),
    "stray": humanoid("stray", "skeleton/stray", extra=[("stray#outer", "skeleton/stray_overlay", 0)]),
    "wither_skeleton": humanoid("wither_skeleton", "skeleton/wither_skeleton", 1.2),
    "piglin": humanoid("piglin", "piglin/piglin"),
    "piglin_brute": humanoid("piglin_brute", "piglin/piglin_brute"),
    "creeper": one("creeper", "creeper/creeper"),
    "pig": mob([("pig", "pig/pig", 0), ("pig#saddle", "pig/pig_saddle", 0, PIG_SADDLE)]),
    "cow": one("cow", "cow/cow"),
    "mooshroom": one("mooshroom", "cow/red_mooshroom"),
    "sheep": mob([("sheep", "sheep/sheep", 0), ("sheep#fur", "sheep/sheep_fur", 0, SHEEP_WOOL)]),
    "chicken": one("chicken", "chicken"),
    "villager": mob([("villager", "villager/villager", 0), *clothes("villager", "villager", VILLAGER_TYPE)], scale=0.9375),
    "wandering_trader": one("wandering_trader", "wandering_trader", scale=0.9375),
    "witch": one("witch", "witch", scale=0.9375),
    "evoker": one("evoker", "illager/evoker", scale=0.9375, hide=("hat",)),
    "illusioner": one("illusioner", "illager/illusioner", scale=0.9375),
    "vindicator": one("vindicator", "illager/vindicator", scale=0.9375, hide=("hat",)),
    "pillager": one("pillager", "illager/pillager", scale=0.9375, hide=("arms", "hat")),
    "vex": one("vex", "illager/vex"),
    "ravager": one("ravager", "illager/ravager"),
    "spider": spider("spider/spider"),
    "cave_spider": spider("spider/cave_spider", 0.7),
    "enderman": mob([("enderman", "enderman/enderman", 0), ("enderman", "enderman/enderman_eyes", EMISSIVE)]),
    "endermite": one("endermite", "endermite"),
    "silverfish": one("silverfish", "silverfish"),
    "iron_golem": one("iron_golem", "iron_golem/iron_golem"),
    "snow_golem": one("snow_golem", "snow_golem"),
    "wolf": mob([("wolf", "wolf/wolf", 0), ("wolf", "wolf/wolf_collar", 0, WOLF_COLLAR)], rot=WOLF_ROT),
    "cat": mob([("cat", "cat/black", 0), ("cat#collar", "cat/cat_collar", 0, CAT_COLLAR)], scale=0.8),
    "ocelot": one("ocelot", "cat/ocelot"),
    "fox": one("fox", "fox/fox"),
    "polar_bear": one("polar_bear", "bear/polarbear", scale=1.2),
    "panda": one("panda", "panda/panda"),
    "rabbit": one("rabbit", "rabbit/brown", scale=0.6),
    "goat": one("goat", "goat/goat"),
    "frog": one("frog", "frog/temperate_frog"),
    "tadpole": one("tadpole", "tadpole/tadpole"),
    "turtle": one("turtle", "turtle/big_sea_turtle"),
    "axolotl": one("axolotl", "axolotl/axolotl_lucy"),
    "bee": one("bee", "bee/bee"),
    "bat": one("bat", "bat", scale=0.35),
    "parrot": one("parrot", "parrot/parrot_red_blue"),
    "allay": one("allay", "allay/allay"),
    "camel": one("camel", "camel/camel"),
    "sniffer": one("sniffer", "sniffer/sniffer"),
    "llama": mob([("llama", "llama/creamy", 0), ("llama#decor", CARPETS, 0, LLAMA_CARPET)]),
    "trader_llama": mob([("trader_llama", "llama/creamy", 0),
                         ("llama#decor", CARPETS + ["llama/decor/trader_llama"], 0, TRADER_CARPET)]),
    "horse": mob([("horse", "horse/horse_white", 0), HORSE_ARMOR_LAYER], scale=1.1),
    "donkey": one("donkey", "horse/donkey", scale=0.87),
    "mule": one("mule", "horse/mule", scale=0.92),
    "skeleton_horse": one("skeleton_horse", "horse/horse_skeleton"),
    "zombie_horse": one("zombie_horse", "horse/horse_zombie"),
    "squid": one("squid", "squid/squid"),
    "glow_squid": mob([("glow_squid", "squid/glow_squid", EMISSIVE)]),
    "dolphin": one("dolphin", "dolphin"),
    "cod": one("cod", "fish/cod"),
    "salmon": one("salmon", "fish/salmon"),
    "pufferfish": one("pufferfish_big", "fish/pufferfish"),
    "tropical_fish": one("tropical_fish_small", "fish/tropical_a"),
    "guardian": one("guardian", "guardian"),
    "elder_guardian": one("elder_guardian", "guardian_elder", scale=2.35),
    "blaze": mob([("blaze", "blaze", EMISSIVE)]),
    "ghast": one("ghast", "ghast/ghast", scale=4.5),
    "magma_cube": one("magma_cube", "slime/magmacube", flags=(SIZE_SCALE,)),
    "slime": mob([("slime", "slime/slime", 0), ("slime#outer", "slime/slime", TRANSLUCENT)], flags=(SIZE_SCALE,)),
    "phantom": mob([("phantom", "phantom", 0), ("phantom", "phantom_eyes", EMISSIVE)], flags=(SIZE_SCALE,)),
    "shulker": one("shulker", "shulker/shulker"),
    "strider": mob([("strider", "strider/strider", 0), ("strider#saddle", "strider/strider_saddle", 0, STRIDER_SADDLE)]),
    "hoglin": one("hoglin", "hoglin/hoglin"),
    "zoglin": one("zoglin", "hoglin/zoglin"),
    "wither": one("wither", "wither/wither", scale=2.0),
    "ender_dragon": one("ender_dragon", "enderdragon/dragon", repeat=DRAGON_REPEAT),
    "warden": one("warden", "warden/warden"),
}

# (entity, metadata index, value mask, value, texture): replaces the first layer's texture. A mask of 0 means "not zero".
VARIANTS = (
    [("horse", 18, 255, i, "horse/horse_" + n) for i, n in
     enumerate(("white", "creamy", "chestnut", "brown", "black", "gray", "darkbrown"))]
    + [("cat", 19, 255, i, "cat/" + n) for i, n in
       enumerate(("tabby", "black", "red", "siamese", "british_shorthair", "calico", "persian", "ragdoll", "white",
                  "jellie", "all_black"))]
    + [("parrot", 19, 255, i, "parrot/parrot_" + n) for i, n in
       enumerate(("red_blue", "blue", "green", "yellow_blue", "grey"))]
    + [(m, 21, 255, i, "llama/" + n) for m in ("llama", "trader_llama")
       for i, n in enumerate(("creamy", "white", "brown", "gray"))]
    + [("axolotl", 17, 255, i, "axolotl/axolotl_" + n) for i, n in
       enumerate(("lucy", "wild", "gold", "cyan", "blue"))]
    + [("rabbit", 17, 255, i, "rabbit/" + n) for i, n in
       ((0, "brown"), (1, "white"), (2, "black"), (3, "white_splotched"), (4, "gold"), (5, "salt"), (99, "caerbannog"))]
    + [("fox", 17, 255, 1, "fox/snow_fox")]
    + [("frog", 17, 255, i, "frog/%s_frog" % n) for i, n in enumerate(("temperate", "warm", "cold"))]
    # later lines win: an angry wolf looks angry even when tame
    + [("wolf", 17, 4, 4, "wolf/wolf_tame"), ("wolf", 21, 0, 0, "wolf/wolf_angry")]
)
