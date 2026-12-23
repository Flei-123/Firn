# tools/fui/cli

The `fui` command: create, run, build and verify fUi apps. Entry point `fui`; called by app authors and by `firn new --app` / `firn build --target`.

- `verbs/` one file per command, `targets/` one file per build target, `template/` one folder per project template.
- `lib/` shared parts: manifest, launch and dev loop, verification, the web server.

Documentation: `docs/fui-build.md`. Gate: `bash tools/fui/fuibuild.sh`.
