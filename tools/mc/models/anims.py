# SPDX-License-Identifier: MPL-2.0
"""Which animator family (lib/mc/entity_models/anim) poses each mob. Mobs not listed only swing head, arms and legs."""

FAMILIES = {
    "chicken": ("chicken",),
    "parrot": ("parrot",),
    "bat": ("bat",),
    "bee": ("bee",),
    "phantom": ("phantom",),
    "vex": ("vex",),
    "allay": ("allay",),
    "dragon": ("ender_dragon",),
    "blaze": ("blaze",),
    "ghast": ("ghast",),
    "squid": ("squid", "glow_squid"),
    "wither": ("wither",),
    "shulker": ("shulker",),
    "fish": ("cod", "tropical_fish"),
    "salmon": ("salmon",),
    "pufferfish": ("pufferfish",),
    "tadpole": ("tadpole",),
    "dolphin": ("dolphin",),
    "turtle": ("turtle",),
    "guardian": ("guardian", "elder_guardian"),
    "silverfish": ("silverfish",),
    "endermite": ("endermite",),
    "goat": ("goat",),
    "golem": ("iron_golem",),
    "hoglin": ("hoglin", "zoglin"),
    "ravager": ("ravager",),
    "strider": ("strider",),
    "wolf": ("wolf",),
    "cat": ("cat", "ocelot"),
    "fox": ("fox",),
    "sheep": ("sheep",),
    "creeper": ("creeper",),
    "rabbit": ("rabbit",),
    "polar_bear": ("polar_bear",),
    "horse": ("horse", "donkey", "mule", "skeleton_horse", "zombie_horse"),
    "llama": ("llama", "trader_llama"),
    "snow_golem": ("snow_golem",),
    "villager": ("villager", "wandering_trader"),
    "witch": ("witch",),
    "illager": ("evoker", "illusioner", "vindicator"),
    "piglin": ("piglin", "piglin_brute", "zombified_piglin"),
    "warden": ("warden",),
    "frog": ("frog",),
    "camel": ("camel",),
    "sniffer": ("sniffer",),
    "pillager": ("pillager",),
    "enderman": ("enderman",),
    "panda": ("panda",),
    "axolotl": ("axolotl",),
}

NAMES = list(FAMILIES)


def family_of(mob):
    """1 based id, 0 = no animator."""
    for i, name in enumerate(NAMES):
        if mob in FAMILIES[name]:
            return i + 1
    return 0
