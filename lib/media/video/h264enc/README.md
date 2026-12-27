# media.video.h264enc

H.264 encoder for live screens in pure Firn: Constrained Baseline, one picture in, one access unit out, no delay.

- Entry point: `h264enc.fi` (`enc_new`, `enc_encode`, `enc_request_key`, `enc_set_rate`, `enc_set_jobs`).
- Passes per picture: `encpix` finds changed 16x16 blocks, `encglobal` recognises scrolling and dragged windows, `encmotion` searches per block, `encrate` picks the QP, `encmb` codes. Slices run in parallel on a `jobs` pool.
- Block coding: `encintra` + `enci4` (prediction), `encdct` + `encresid` (transform, quantiser, reconstruction), `encvlc` + `encbits` (CAVLC), `enchdr` (parameter sets).
- Blocks at rest are re-coded at a finer QP until the picture is sharp; after that `enc_encode` returns `EN_NONE`.
- The encoder keeps the decoder's picture (`enc_picture`). It must match a real decoder bit by bit: `tests/5111_cast_h264_roundtrip.fi` (own decoder), `tools/h264enc/check.sh` (ffmpeg).
- Not done: sub-pixel motion, deblocking, CABAC.
