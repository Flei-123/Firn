# tools/mc/android -- mcplay as an Android app

`build.sh <out.apk> [arm64|x86_64|both]` packs `demos/mcplay` with `tools/android/build.sh`; `env.txt` holds the default
`NAME=VALUE` settings that go into the APK. No Mojang files are packed.

`build.sh --component <dir> [abi]` runs the same build but writes only `jniLibs/<abi>/libmcplay.so` and `assets/` (with
`firn-versions.json`) for an app that hosts the game (FleiLauncher, `scripts/android/build.sh` there). The host sets
`MCPLAY_ASSET_FETCH=0` and points `MC_VANILLA_JAR`, `MC_VANILLA_ASSETS`, `MCPLAY_GAME_DIR` and `MCPLAY_CONFIG` at its
own folders through the intent extra.

Launch parameters: intent string extra `env` (one `NAME=VALUE` per line), then `<app files>/env.txt`, then the APK's
`env.txt` (`lib/@android/plat/envblob.fi`). `MCPLAY_SESSION` takes the session text (`host=`, `port=`, `name=` lines; a literal `\n` inside the value is a line
break), `MC_VANILLA_JAR` the path of a client jar. Without a jar the first start offers to download jar and sounds from
Mojang (`lib/mc/assetfetch`, `MCPLAY_ASSET_FETCH=1` in `env.txt`).

GLES 3.0 / 3.1 take the GL path without buffer textures (`lib/@android/gpu/gl_dialect.fi`); `MCPLAY_GFX=vk` selects Vulkan. Log: `<external files>/stdout.txt`.
Test: `tests/8160_mc_touch.fi`.
The synthesised sound bank (`tools/sounds/mc.json`) is generated at build time into `assets/sounds` and unpacked at the
first start (`lib/plat/bundled_assets.fi`). The APK carries no Mojang files.
