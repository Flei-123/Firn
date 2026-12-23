# lib/@android/services

The Android backend of `lib/services` (picked by the compiler for `*-android`): `svcos.fi`.

- Pickers and dialogs run on the activity `org.firn.FirnPick` through `lib/plat/android/pickreq.fi`; the APK needs
  `tools/android/build.sh --pick`. One question at a time; the answer is collected by `svc.poll` (`os_pump`).
- The clipboard is `std.clipboard` (`lib/@android/std/clipboard.fi`).
- Tests: `tools/services/conformance.sh` (compile), `tools/services/android_live.sh` (emulator, also part of
  `tools/android/accept.sh`).
