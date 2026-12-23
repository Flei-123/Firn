# lib/services

The platform services an app needs beyond a window: file open/save, clipboard, message/confirm, storage, directories.
Contract: `docs/services-contract.md`.

- Entry points: `svcfile`, `svcclip`, `svcdialog`, `svcstore`, `svcdir`, `svcmut`; `svc` (status codes, capabilities,
  the reply queue). Everything that asks the user answers through `svc.poll`.
- `svcos*.fi` are the backends for Linux and Windows; `lib/@web/services` and `lib/@android/services` replace them.
  `svcclipos.fi` is the clipboard shared by the operating-system backends.
- fUi apps use the adapter `lib/fui/services.fi`.
- Tests: `tools/services/conformance.sh` (native, web, Wine, Android compile; `ANDROID_LIVE=1` adds the emulator),
  `tests/6705_services_headless.fi`, `tools/fui/services_main.fi`.
