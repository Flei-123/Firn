# tools/mc/android -- mcplay as an Android app

`build.sh <out.apk> [arm64|x86_64|both]` packs `demos/mcplay` with `tools/android/build.sh`; `env.txt` holds the default
`NAME=VALUE` settings that go into the APK. No Mojang files are packed.

Launch parameters: intent string extra `env` (one `NAME=VALUE` per line), then `<app files>/env.txt`, then the APK's
`env.txt` (`lib/@android/plat/envblob.fi`). `MCPLAY_SESSION` takes the session text (`host=`, `port=`, `name=` lines; a
literal `\n` inside the value is a line break), `MC_VANILLA_JAR` the path of a client jar (untested on Android).

GLES older than 3.2 draws on the CPU (`lib/@android/gpu/gl_dialect.fi`). Log: `<external files>/stdout.txt`.
Test: `tests/8160_mc_touch.fi`.
The synthesised sound bank (`tools/sounds/mc.json`) is generated at build time into `assets/sounds` and unpacked at the
first start (`lib/plat/bundled_assets.fi`). The APK carries no Mojang files.
