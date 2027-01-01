# lib/jpeg

JPEG decoder (baseline and progressive) to RGBA; same pixels as libjpeg. The encoder is
`lib/photo/jpegenc.fi`.

- Entry: `jpeg.fi` (`jpeg_decode`), used by `lib/image`, `lib/fui`, `lib/photo`.
- `jpeg_idct.fi` inverse DCT, `jpeg_upsample.fi` chroma upsampling, `jpeg_color.fi` to RGBA.
- Tests: `tests/1916_jpeg.fi`, `tools/libmvp/run.sh`, `bench/libs/check_decoders.py`.
- firnc1 must keep compiling it, so no vector intrinsics.
