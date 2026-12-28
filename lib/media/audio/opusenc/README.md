# lib/media/audio/opusenc

Opus encoder for live sound: 48 kHz, one or two channels, packets of 5, 10 or 20 ms, constrained variable bit rate,
full bandwidth. Only the CELT layer. Callers import `media.audio.opusenc.encoder`, or `media.audio.livesound` for the
whole way from recorded sound to packets and back. User documentation: `docs/AUDIO.md`, "Live sound".

One packet runs through the files in this order:

| file | what |
|---|---|
| `encoder.fi` | state, the order of the steps, the packet |
| `input.fi` | samples to one pre-emphasised signal per channel, silence |
| `prefilter.fi`, `pitch.fi` | takes the harmonics of a pitched sound out before the transform |
| `transient.fi` | attacks: one long or 2 to 8 short transforms |
| `mdct.fi`, `fft.fi` | the transform |
| `energy.fi` | level of every band: measured, sent |
| `boost.fi`, `tf.fi`, `spread.fi`, `stereo.fi` | the choices per band and frame |
| `rate.fi` | size of the packet |
| `shape.fi`, `lattice.fi` | what is inside the bands |
| `fmem.fi` | arrays of f32 and i32 by address |

Shared with the decoder in `../opus`: tables, `celt_alloc` (bits per band), `range_enc` next to the range decoder.

Left out compared with libopus: the tonality analysis (complexity 7+) and the double trial of stereo angles
(complexity 8+). Together they are worth 0.3 dB on music and 2 dB on pure tones, far below audibility at 128 kbit/s.

Tests: `tools/audio/opusenc/run.sh` (against libopus), `tools/audio/live/` (a real Windows).
