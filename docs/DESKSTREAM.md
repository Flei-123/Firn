# deskstream: one core for screen sharing and remote control

`lib/deskstream` captures a Windows screen, scales and encodes it on the graphics card, decodes the stream again and
injects mouse and keyboard. Firn programs import it; every other language loads `deskstream.dll` (C ABI, about 260 KB, no
further dependencies). A faster core is a new DLL, the programs around it stay as they are.

## Building the DLL

```
firnc --shared --target=x86_64-windows --opt-level=release-fast --header=deskstream.h -o deskstream.dll \
      lib/deskstream/capi.windows.fi
```

`bash tools/deskstream/run.sh --out DIR` does the same, checks it under Wine and adds `host.exe`.

## Host

```c
uint64_t s = ds_open(0, 1920, 1080, 60, 12000);   // screen, largest size, frames per second, kbit/s; 0 = ds_error
DsUnit u;
while (running) {
    int r = ds_next(s, 100, &u);                  // 1 = unit, 0 = nothing changed, -1 = no picture right now
    if (r == 1) send((void *)u.data, u.len, u.key);
}
ds_close(s);
```

* The picture keeps the shape of the screen and is never larger than it; `u.w`, `u.h` can change (new resolution).
* `-1` is not final (lock screen, UAC prompt, driver reset): keep calling, the stream returns with a key frame.
* `ds_key` makes the next unit a key frame, also while nothing moves. `ds_bitrate` works on the running stream.
* The pointer is not in the picture. `ds_cursor` gives the tip in desktop pixels.
* The process should be DPI aware (per monitor v2), else Windows reports scaled coordinates.
* The program must run in the user's session. A service in session 0 cannot duplicate the desktop.
* One handle belongs to one thread at a time. The octets of a unit stay valid until the next call with that handle.

## Viewer

```c
uint64_t v = ds_view_open((uint64_t)hwnd);        // any window or child window; 0 = ds_error
if (ds_view_push(v, unit, len) < 0) ask_for_key();
ds_view_redraw(v);                                // on WM_SIZE, while nothing new arrives
ds_view_close(v);
```

Decoding (DXVA), colours, scaling and showing stay on the graphics card. The picture keeps its shape; `ds_view_area` says
where it is, to translate the mouse. Firn programs import `deskstream.view`. A newer picture replaces one that still waits
for the screen, so nothing queues up. A card that cannot decode H.264 gets the pictures from the software decoder.

For pictures in memory: `ds_dec_open`, `ds_dec_push` (NV12: `y`, `uv`, `stride`, `w`, `h`), `ds_dec_rgba`, `ds_dec_close`. Colours are BT.601 studio
range. The size given to `ds_dec_open` is a hint; the stream decides.

## Sound

`audio.loopback`, `media.audio.livesound` and `audio.livebuf`: see [AUDIO.md](AUDIO.md), "Live sound".

## Input

`ds_mouse_to` (desktop pixels, all screens), `ds_mouse_by`, `ds_mouse_button`, `ds_wheel`, `ds_key_press` (virtual-key code).
Asking the user for permission is the job of the program.

## How a picture travels

1. Desktop duplication reports the changed rectangles; only those are copied into the scaler's source texture.
2. The D3D11 video processor scales, rotates and converts to NV12 in one blit into one of three ring textures.
3. The hardware encoder reads that texture through a shared device manager. No pixel crosses the bus.
4. `ds_next` waits for the unit of this very picture. A core that only collects what happens to be ready hands every picture
   out with the next one: a frame late while things move, and the last change stays inside until something else moves.

Without a hardware encoder that takes textures the NV12 picture is read back and goes to a hardware or software encoder.

## Measuring

Copy `deskstream.dll` and `host.exe` to the machine and run in the user's session:

```
host.exe run <screen> <seconds> <fps> <max_w> <max_h> report.txt [picture.bmp]
```

It moves a small window, streams, decodes and compares the result with GDI's picture of the same screen.
Windows 11, RTX 3060, 28.12.2026, a CUDA training running beside it:

| | 3440x1440 to 1920x802, 60 fps | 2560x1440 (virtual screen), 120 fps asked |
|---|---|---|
| units per second | 60.1 | 56.3 |
| changed picture to finished unit | median 3.75 ms, p95 4.8 ms | median 4.7 ms, p95 6.9 ms |
| decode to memory (`ds_dec_*`, not the viewer) | median 3.8 ms | median 8.6 ms |
| NV12 to RGBA (CPU, one thread) | 2.2 ms | 4.5 ms |
| mean difference to the screen | 2.0 of 255 | 4.9 of 255 |

The viewer, `viewer.exe CLIP FPS W H report.txt` with a clip from `tools/deskstream/clip.py`, same machine (one unit in
until the graphics card has finished the picture in the window):

| | 3840x2160, 60 fps | 2560x1440, 60 fps |
|---|---|---|
| unit to finished picture | median 6.85 ms, p95 11.2 ms | median 4.62 ms |
| pictures per second | 60.2; 140 without a limit | 60 |
| CPU | 15 % of one core | |

`tools/deskstream/codec.fi` checks the way through memory (1280x720 NV12 octets in, unit out, decoded again); it needs no
desktop. Same machine: 90 of 90 pictures, 2.4 ms from memory to unit, mean luma difference 0.03 of 255.

## Honest limits

* D1 Measured on one real machine (NVIDIA). Intel, AMD, rotated screens and the software encoder are written but not run.
* D2 Windows only. Linux, macOS and Android need their own `host`; the C interface stays the same.
* D3 `ds_dec_*` copies every picture to memory, the slowest step at 2560x1440. To show pictures use `ds_view_*`.
* D4 The DLL has no sound (the Firn modules above do), no pointer picture (only its position), no HEVC or AV1, no packet loss recovery: the transport is the caller's.
* D5 Adapters without a video processor (basic display driver) cannot stream; there is no GDI fallback.
