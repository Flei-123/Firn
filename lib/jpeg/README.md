# lib/jpeg

JPEG decoder (baseline and progressive) to RGBA; same pixels as libjpeg. The encoder is
`lib/photo/jpegenc.fi`.

- Entry: `jpeg.fi` (`jpeg_decode`; `jpeg_probe` + `jpeg_decode_rows` for row by row output without holding
  the picture), used by `lib/image`, `lib/fui`, `lib/photo`.
- `jpeg_exif.fi` EXIF orientation.
- `jpeg_output.fi` coefficients to RGBA rows, one MCU row at a time.
- `jpeg_dct_lanes.fi` block, transpose and rotations shared by the inverse and the forward DCT;
  `jpeg_fdct.fi` forward DCT and quantization for the encoder (`lib/photo/jpegenc*.fi`).
- `jpeg_huff.fi` bit reader and Huffman tables.
- `jpeg_idct.fi` inverse DCT (`jpeg_idct_simd.fi`: eight lanes, used while the values fit 16-bit
  butterflies), `jpeg_upsample.fi` chroma upsampling
  (`jpeg_upsample_simd.fi` its inner columns), `jpeg_color.fi` to RGBA
  (`jpeg_color_simd.fi`: the YCbCr case, eight pixels per step).
- Tests: `tests/1916_jpeg.fi`, `tests/8482_jpeg_rows.fi`, `tests/8461_*`, `tests/8471_*` (vector against scalar IDCT), `tests/8472_*`, `tests/8473_*` and `tests/2966_*` (encoder), `tools/photo/jpegenc_pil.py`, `tools/libmvp/run.sh`, `bench/libs/check_decoders.py`.
- Vector code of decoder and encoder stays within SSE2 (no CPU check needed); both compilers build it.
