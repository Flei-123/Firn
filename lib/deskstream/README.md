# lib/deskstream

One screen as an H.264 stream, the way back to a picture, and mouse and keyboard: the shared core for screen sharing and
remote control. Windows only so far. User documentation: `docs/DESKSTREAM.md`.

| file | what |
|---|---|
| `host.windows.fi` | the stream: capture, pacing, recovery, encoder; what Firn programs import |
| `view.windows.fi` | access units to a picture in a window; what Firn programs import |
| `h264dec.windows.fi` | access units to NV12, as a texture or in memory |
| `capi.windows.fi` | the C interface, root file of `deskstream.dll` |
| `screens.windows.fi` | all screens over all graphics adapters |
| `dupl.windows.fi` | DXGI desktop duplication into a texture, pointer position |
| `blit.windows.fi` | the video processor: scales, rotates, converts colours; used by `vproc` and `show` |
| `vproc.windows.fi` | BGRA to scaled NV12 on the graphics card |
| `show.windows.fi` | an NV12 texture into a window |
| `h264enc.windows.fi` | Media Foundation encoder, fed with textures or memory |
| `mf.windows.fi`, `d3d.windows.fi` | the Media Foundation and Direct3D 11 calls used above |
| `fault.fi` | text of the last failure |

Input goes through `lib/input/sendinput.fi`, COM through `lib/plat/com.windows.fi`.
Tests: `tools/deskstream/run.sh` (Wine: build, exports, failures), `host.exe run`,
`viewer.exe` and `tools/deskstream/codec.fi` on a real Windows, `tests/7872`.
