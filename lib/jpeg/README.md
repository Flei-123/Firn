# lib/jpeg

JPEG decoder (baseline and progressive) to RGBA; same pixels as libjpeg. The encoder is
`lib/photo/jpegenc.fi`.

- Entry: `jpeg.fi` (`jpeg_decode`), used by `lib/image`, `lib/fui`, `lib/photo`.
- `jpeg_idct.fi` inverse DCT, `jpeg_upsample.fi` chroma upsampling
  (`jpeg_upsample_simd.fi` its inner columns), `jpeg_color.fi` to RGBA
  (`jpeg_color_simd.fi`: the YCbCr case, eight pixels per step).
- Tests: `tests/1916_jpeg.fi`, `tools/libmvp/run.sh`, `bench/libs/check_decoders.py`.
- Vector code stays within SSE2 (no CPU check needed); both compilers build it.
