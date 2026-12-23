# VIEWERS -- in-app file viewing and playback (no download)

Goal (Boss, 2026-10-31): Orbit / FirnChat (Firn + fUi, WASM in the browser and native) shows and plays files in place:
PDF, DOCX (later XLSX/PPTX/ODT), images, audio (MP3/Opus/AAC/FLAC/WAV/Vorbis), video, text/code with highlighting, Markdown.
Everything is built as reusable Firn libs first; Orbit integration comes after.

## Layers

| Layer | Dir | Rule |
|---|---|---|
| Sniff + registry | `lib/docview/kind.fi` (+ `kinds`, `magic`, `container`, `dvbytes`), `lib/docview/registry.fi` | magic/extension -> `Kind`; one registry of openers, no special cases in callers |
| Document model | `lib/docview/<format>/` | parse only, no UI; `Doc` handle: `doc_open(bytes) -> Doc`, `doc_pages`, `doc_page_size`, `doc_render(page, scale, out_rgba)`, `doc_text(page)`, `doc_free` |
| Media model | `lib/media/` | `AudioSource`: `probe`, `read_f32(frames)`, `seek`, `duration`; `VideoSource`: `probe`, `next_frame -> yuv/rgba + pts`, `seek`; A/V clock in `lib/media/clock.fi` |
| Widgets | `lib/fui/kitdoc*.fi`, `lib/fui/kitplayer*.fi`, `lib/fui/kitcode*.fi` | fUi widgets over the models only (page strip, zoom, search, seek bar, volume) |
| Lazy loading | `lib/docview/lazy.fi` | codecs/parsers registered by name, pulled in on first use (WASM size) |

All libs: no native-only calls in model layers, must build for `wasm32-browser`, one small module per concern, English only, no comments.

## Inventory (2026-10-31)

| Need | Where it exists | State |
|---|---|---|
| PDF read/render | OrientOS `lib/pdfread/*` (5.0k lines, own SVG painter via lib/svg, checked against poppler: serif.pdf 0.87 gray distance); Certus `lib/pdf/*` (13.5k lines + 15k font data: ppage/pfont/prast/pfill/pform/pannot/filter/obj/doc) | not in Firn. Firn `lib/pdf` is a WRITER only. OrientOS: no embedded fonts, no shading/pattern, no JBIG2/JPX/CCITT, no links. |
| PDF text/search | OrientOS `pdftext.fi` | not in Firn |
| DOCX/ODT/XLSX/PPTX | nothing | `lib/zip` + `std.xml` exist; no OPC/WordprocessingML model, no flow layout for rich text |
| Markdown | Firn `lib/markdown` + `fui/kitmd*` | done |
| Code highlight | Firn `lib/highlight` (16 langs) | done; more langs possible |
| Images | Firn `image.picture` (PNG/JPEG/WebP/GIF), `jxl`, `av1/avif`, `svg` | done; BMP/ICO/TIFF missing |
| MP3 | Firn `ton/mp3.fi` (gapless, bit exact tests) AND Certus `media/mp3.fi` | duplicate; keep Firn |
| Vorbis/Ogg | Firn `ton/vorbis*.fi`, `ton/ogg.fi` AND Certus `media/vorbis.fi`, `ogg.fi` | duplicate; keep Firn |
| FLAC, AAC, Opus (SILK+CELT), WAV | Certus `media/flac.fi`, `aac.fi`, `opus*.fi`/`celt*`/`silk*`, `player.fi` (WAV) | not in Firn; Firn `audio.engine` has `engine_load_wav` only |
| MP4 / WebM / EBML demux | Certus `media/mp4.fi`, `webm.fi`, `ebml.fi`, `webm_ogg.fi` | not in Firn |
| H.264 | Certus `media/h264.fi` (9.2k lines, CAVLC+CABAC, I/P/B, no interlace); Firn `cast/h264dec.fi` (244 lines) | Certus one is the real decoder |
| VP8/VP9 | Firn `media.video.vp8.*`, `vp9.*`, sources `vidvp8`/`vidvp9` (registered in `vidmulti`) | done; VP9: WASM 221/920 KB (fast/safe), 720p inter 226 M instr/frame |
| AV1 video | Firn `av1` = still image (AVIF) only | GAP (inter frames exist in tables: av1interm; check) |
| A/V sync + audio out | Certus `media/player.fi` (audio engine), `audio_*.fi` backends; Firn `audio.sink`, `audio.player` | unify on `audio.sink` |
| WASM audio/video output | Firn `plat/web` | needs WebAudio sink + canvas blit check |

## Gaps list (to fill)

1. G1 `lib/docview` core: sniff, registry, `Doc` API, lazy table.
2. G2 PDF: lift best of OrientOS pdfread / Certus pdf into `lib/docview/pdf`; embedded fonts, links, text extraction, search.
3. G3 Office: OPC container, DOCX model + flow layout (headings, runs, lists, tables, images); XLSX/PPTX/ODT later.
4. G4 Audio: FLAC, AAC (m4a), Opus, WAV, unified `AudioSource` over Firn mp3/vorbis.
5. G5 Video: MP4/WebM demux, H.264 lifted from Certus, YUV->RGBA; VP8/VP9/AV1 as gaps.
6. G6 Widgets: kitdoc (paged view), kitplayer, kitcode (highlighted text view), sniffed dispatcher widget.
7. G7 WASM: size budget per lib, lazy loading, WebAudio sink.
8. G8 Orbit integration (separate project "Fleitec All-in-One"): chat preview + fullscreen viewer.

## Reference checks

* PDF: `pdftoppm -r 72` PSNR/mean abs diff per page, `pdftotext` text equality.
* DOCX: no LibreOffice on the server; text extraction vs python zipfile/xml, structure counts; render check by eye only.
* Audio: `ffmpeg -f f32le` PCM vs ours (max abs diff / SNR), duration vs `ffprobe`.
* Video: `ffmpeg -f rawvideo` frames vs ours (bit exact for H.264).
* Fuzz: mutated/truncated files must never crash or hang (error code only).

## G5 Video (2026-10-31)

| Module | Role |
|---|---|
| `lib/media/mp4.fi`, `webm.fi`, `ebml.fi` | container parsers (classic + fragmented MP4, WebM/Matroska) lifted from Certus, MPL-2.0 |
| `lib/media/demux.fi` | one track API over both: `demux_open`, `demux_find_track`, `demux_track_*`, `demux_nsamples/off/size/pts_us/dts_us/sync`, `demux_seek_sync`, `demux_track_skip_us`; pts in microseconds, ffmpeg-style (edit list / Opus delay applied, audio may start negative); sample ranges outside the file read as size 0 |
| `lib/media/input.fi` | bytes from a memory image or a reader callback; `demux_open_input` + `demux_sample_fetch` keep big files on disk |
| `lib/media/audio/track_src.fi` | `AudioSource` over one container audio track (AAC, MP3, Opus, Vorbis, PCM), packet by packet |
| `lib/media/audio/stretch.fi` | tempo change without pitch change (0.5x-2x) on interleaved f32 |
| `lib/media/video/vidsource.fi` | `VideoSource`: `vs_open`, `vs_width/height/fps_milli/duration_us/codec`, `vs_next_frame(out_rgba, &pts)`, `vs_seek` (keyframe), `vs_close`; unsupported codecs open with `VS_ERR_UNSUPPORTED` but still probe |
| `lib/media/video/convert.fi` | scalar YUV420 -> RGBA (BT.601 / BT.709 by stream matrix) |
| `lib/media/video/sync.fi` | pure model `sync_decide(frame_pts, clock_us, early, late)` -> SHOW / WAIT / DROP, driven by the audio clock (`lib/media/clock.fi`) |
| `lib/media/video/h264/*.fi` | H.264 decoder (CAVLC+CABAC, I/P/B, 8x8, weighted, direct, multi-slice, cropping; no interlace) split into 28 modules; public API in `params` (`H264`, `h264_new`), `nal` (`h264_config_avcc/decode/flush/output/reset`), `pics` (`h264_free`), `types` (`Frame`) |

Division with `lib/cast/h264dec.fi` (244 lines): the cast decoder is the tiny baseline-only decoder paired with `cast/h264enc` (RTP/RTSP round trip tests). It stays; real files (any profile, B-frames) go through `media.video.vidsource`. Pointing cast at the lifted decoder is a roadmap item.

Lifted from Certus `lib/media/h264.fi` (9.2k lines): the helper threads (deblock/recon, futex), the breath hook and `thr.*` were removed (single thread, no platform dependency), so it builds for `wasm32-browser`; comments stripped; code tables in `h264/tables.fi`.

Checks: `tools/media_video/run_h264.sh` (10 x264 clips vs `ffmpeg -f rawvideo`, bit exact), `run_demux.sh` (packets/pts/flags vs ffprobe), `fuzz.py` (mutated/truncated MP4/WebM/H.264), tests `6410_media_video_demux`, `6411_media_video_source`. Fuzz: 30000 tool runs (seeds 21,42,77,901-903 x 2500), 0 panics, 0 hangs; use `+%`/`-%`/`*%` and clamped `ebml_u32`/`ebml_i64` for untrusted sizes.
Numbers: 720p high-profile decode 79.8 M instructions/frame (callgrind, release-fast); wasm32-browser VideoSource+demux+h264: 221 KB release-fast, 795 KB release-safe.
## G2 PDF viewer (lib/docview/pdf)
- Base: Certus lib/pdf renderer (chosen by measurement vs OrientOS pdfread, 36 comparable corpus files, pdftoppm -r 72 page 1: median MAD 5.36 vs 6.66, PSNR 19.9 vs 18.4). Fixed horizontal-edge bug in prast: mean MAD 12.89 -> 12.48, mean PSNR 20.25 -> 21.31 (OrientOS 16.77 / 19.42).
- Modules (flat unique names, module name = last path segment): pobj, pdoc (parser/model), filter, prast, pfont, ppage (render+text), pannot, pform, textfold, pdf (facade), opener (docview registry).
- API (pdf.fi): pdf_new, pdf_open, pdf_free, pdf_error, pdf_pages, pdf_page_size, pdf_render (+pdf_pixels/width/height, RGBA opaque), pdf_text (UTF-8), pdf_find (count + u32 codepoint offsets), pdf_links (rects in page space, origin top-left, URI).
- Registry: `opener.pdf_install_lazy()` registers kind KIND_PDF as "pdf.native" (lazy). Not part of install_builtin on purpose: static font data (364 KB) is only linked by apps that call it.
- Checks: tests/docview_pdf_basic.fi, tests/docview_pdf_registry.fi; tools/docview/pdf_compare.py (pdftoppm), pdf_textcmp.py (pdftotext word match page 1: 97.56 % over 27 files, 8291 words), pdf_fuzz.py (2400 mutated/truncated runs, 0 crashes, 0 hangs).
- Size: wasm32-browser probe 1 096 010 B, of which 364 KB built-in font data (11 substitute faces). Fonts now come from `docview.facestore` (native: embedded `pdffonts_data`; wasm32-browser overlay `lib/@web/docview/facestore.fi` pulls each face from the host on first use, see `Lazy fonts` below).
- Gaps: embedded fonts (FontFile2/CIDToGIDMap; cr-artikel text match 22 %), encryption (RC4/AES, empty user password), SMask in ExtGState, CCITTFax, glyph boxes for search highlight, /Rotate in links, named destinations.
## Status G3 DOCX (2026-10-31)

- Modules `lib/docview/office/`: opc, ooxml, dx_load/dx_model (container + model), dx_body/dx_para/dx_inline/dx_pr/dx_props/dx_style/dx_num/dx_sect (WordprocessingML parser), dx_atoms/dx_brk/dx_emit/dx_play/dx_tlay/dx_lay/dx_prim (layout), dx_page (pagination), dx_view (handle), dx_paint (RGBA painter), dx_text, dx_open (opener).
- Registry: `dx_open.docx_install_lazy()` registers KIND_DOCX as "docx.native" (lazy). Not part of install_builtin on purpose (font data + image decoders are linked only by apps that call it).
- Checks: tests/6404_docview_docx.fi (zip built in the test, kind sniff, pages, size, render, text, closed doc on garbage); tools/docview/docx_fixtures.py (python-docx, 16 fixtures) + docx_textcmp.py (page text vs zipfile+ElementTree word oracle: 16/16 equal); docx_fuzz.py (XML mutation, byte mutation, deep nesting, 20-200 MB text bomb, 60k paragraphs).
- Fixes: long words split over lines kept only the last chunk (strip_trailing cut the pushed chunks), PAGE/NUMPAGES fields without a `separate` fldChar (python-docx style) were not emitted, attribute integers are clamped to 2e9 (i32 cast panics found by fuzz).
- Size: wasm32-browser probe `tools/docview/docx_wasm_probe.fi` 867 KB release-fast, 1.61 MB release-safe.
- Gaps: text boxes skipped, anchored images drawn inline, vMerge only empty cells, row taller than page not split, contextualSpacing, page number restart, header/footer not in text.

## Status G1 + G6 (2026-10-31)

Module names are unique on purpose: Firn resolves a module by its LAST path segment, so `docview.dvdoc` (not `doc`, clashes with `markdown.doc`), `dvbytes` (`std.bytes`), `dvinstall` (`pack.install`), `dvstrip` (`fui.layout`).
`image.picture` and `fui.*` cannot be imported into one program (both pull a module named `icons`); the image opener therefore uses `fui.uiimagedec` and `docview.resample`.

### Core (`lib/docview`)

| Module | Role |
|---|---|
| `kinds` | `KIND_*` constants (pdf, docx, xlsx, pptx, odt, zip, png, jpeg, webp, gif, jxl, avif, svg, mp3, ogg, opus, flac, wav, m4a, mp4, webm, markdown, text, code), `kind_name`, `kind_family` |
| `kind` | `sniff(p, n, name) -> Kind` (magic first, zip entries for Office/ODT, svg, then text by extension: markdown / code via `highlight.hl_language` / text), `code_language(name)` |
| `registry` | `register(name, kind, DocOps) -> bool` (same name replaces), `unregister`, `find_by_kind` (last registration wins), `find_by_name`, `has_kind`, `registry_reset`; `DocOps` = `open(p, n) -> handle`, `pages`, `page_size`, `render`, `text`, `free` (start from `ops_empty()`) |
| `lazy` | `lazy_register(name, kind, init)`, `lazy_ensure_kind`, `lazy_ensure_name`; the init function calls `registry.register` on first use only |
| `dvdoc` | `Doc`, `doc_open(p, n)`, `doc_open_named(p, n, name)`, `doc_open_kind`, `doc_pages`, `doc_page_size(page, &w, &h)`, `doc_render(page, scale, &Buf rgba, &w, &h)`, `doc_text(page, &Buf)`, `doc_free`, `doc_is_flow` |
| `dvinstall` | `install_builtin()` registers lazy openers: text, code, markdown (flow docs, 1 page, text = source) and png/jpeg/webp/gif (1 page, bilinear scaled RGBA) |
| `dvstrip`, `search`, `pagecache` | page strip layout (zoom, fit width, visible range), text search over `doc_text`, LRU render cache |

Opener contract for other workers: `registry.register("pdf.main", kinds.KIND_PDF, ops)` from an init function and `lazy.lazy_register("pdf.main", kinds.KIND_PDF, init)`; `doc_render` writes straight RGBA (`uiimage` pixel layout) into the Buf; failures return `false`/0, never crash.

### Widgets (`lib/fui`)

* `kitdoc`: `DocView` page strip (wheel, zoom in/out/set, fit width, next/prev/goto page, search with hit marker bar, status text, lazy visible-page render through the cache).
* `kitcode`: `CodeView` highlighted text with line numbers (visible lines only, mono face from font slot 1).
* `kitview`: `View` dispatcher bytes + name -> pages (kitdoc), code/text (kitcode), markdown (`fui.markdownview`), media (`kitplayer.PlayerView`, heap object, opened per file, no autoplay), unsupported placeholder. Media API: `view_press/move/release/key/char/wheel/tick/animating`, `view_media(v)` for the `PlayerView`.
* `kitplayer` (+ `kpdraw` painting, `kpicon` SVG-path icons, `kplayout` hit rects): `PlayerView` = `Player` + `Layout` + drag state. `pv_draw` (audio: accent play disc, name, `pl_info`; video: frame fitted with `fit_rect`, centre play overlay when not playing; bottom bar: play/pause/replay, times, seek bar with thumb, mute, volume), `pv_press/move/release` (seek scrub, volume drag, play, surface click toggles), `pv_key` (arrows skip 5 s/volume, Home/End, Enter), `pv_char` (space/k toggle, m mute, j/l +-10 s), `pv_wheel` (volume), `pv_tick` (`pl_update`, true = redraw), `pv_animating`. Codecs are injected, not linked: `view_set_installer`/`pv_set_installer` (audio, `fn(*mut Registry, fmt)`: `kpcodecall.install_for` = all, `kpcodecwav.install_for` = WAV only, default `install_none`) and `view_set_video_ops`/`pv_set_video_ops` (`media.video.vidops.VideoOps`: `kpcodecvid.video_ops()` = H.264/MP4/WebM via `vidh264`, default `vo_none`). A build that does not import `kpcodecall`/`kpcodecvid` does not pull those codecs.
* Video frames are drawn with `uiimage.image_draw_keyed(z, im, x, y, w, h, key)`: the GPU photo texture is a SINGLE slot keyed by `key`, so a frame is uploaded once (key = open generation, frame number, buffer address) and not re-uploaded on repaints; the sampled-pixel key of `image_draw_rect` is NOT used for video (two frames with equal sample points would show a stale texture). No GPU: per-pixel path as for any image.

Tests: `tests/6400`-`6403_docview_*.fi`, `tests/6415_kitplayer_view.fi` (video + WAV + broken file through `kitview`: draw pixels, play/seek/volume/mute/keys). Shot tool `tools/fui/kpview_main.fi` (`firnc -o kpview tools/fui/kpview_main.fi && kpview <dir>` writes kpview-{audio-dark,audio-light,audio-narrow,video-dark,video-narrow}.png, last line KPVIEW PASSED). `wasm32-browser` sizes (`bash tools/fui/kpview_wasm_sizes.sh`, whole module incl. fUi, release-fast / release-safe): all codecs + H.264 (`kpview_wasm_probe`) 1.43 MB / 3.64 MB; WAV only (`kpview_wasm_wav`) 0.97 MB / 2.24 MB; kitview without any media codec (`kpview_wasm_docs`) 0.97 MB / 2.23 MB; docview only, no player (`kpview_wasm_kitdoc`) 0.79 MB / 1.97 MB.
* WebAudio (G7): `lib/plat/webaudio.fi` (externs) + overlay `lib/@web/audio/sink.fi` (device sink; file/raw sinks become counting null sinks) + host `demos/webdemo/webaudio.js` (loaded by `firn.js`). AudioWorklet (Blob module) with ScriptProcessor fallback (`?audio=script` forces it); 500 ms ring, `room` = cap - (pushed - played); `played` = frames consumed minus `baseLatency+outputLatency` (jumps to `pushed` when the queue is empty), so `media.clock` (written - latency) follows the sound, not the wall clock. Autoplay: context created/resumed at `sink_open`, and resumed on the first pointerdown/keydown/touchend/click; until then `played` stays 0 and the clock stands still. Needs a secure context for AudioWorklet (localhost/https), else ScriptProcessor. Check: `tools/libmvp/check_webaudio.cjs` + `webaudio_probe.fi` (Chromium, 30 checks: tone seen by an AnalyserNode, clock = audio, pause/resume/seek/end, autoplay block simulated).

## G4 audio status (2026-10-31)

API: `lib/media/audio/source.fi` (`AudioSource`: `source_open`, `source_info`, `source_read_f32`, `source_seek`, `source_seek_ms`, `source_close`), `sniff.fi` (magic-byte sniffer), `open.fi` (`open_bytes`), `all.fi` (`register_all`; apps import single codecs to keep WASM small), clock `lib/media/clock.fi`.
Codecs done: WAV (u8/s16/s24/s32/f32/f64/A-law/mu-law), MP3 (`mpeg.fi`, gapless Xing/LAME, seek), Ogg Vorbis (`ogg_vorbis.fi`), FLAC (`flac.fi` over `flac_dec.fi`, lifted from Certus). Module names avoid the basenames `mp3`/`vorbis` (an import of `ton.mp3` resolves wrongly next to a module of the same basename).
Cross-check: `python3 tools/media/audio_cross.py` (ffmpeg f32le: WAV/FLAC bit-exact, MP3 SNR ~79-83 dB with identical length, Vorbis maxdiff 1e-7, seek, fuzz 2000 runs without crash or hang).
WASM (wasm32-browser, probe `tools/media/audio_wasm_probe.fi`, whole module): wav 25.7 KB, flac 45.7 KB, ogg_vorbis 122.9 KB. MP3 builds for wasm32-browser: the SIMD kernels live in `ton/mp3_vec.fi`; the web overlay `lib/@web/ton/mp3_vec.fi` is GENERATED (`python3 tools/media/gen_mp3_soft.py`) from it onto the software lanes `ton/v4soft.fi`. Output is bit-identical to native (mp3/aac CRC under node = native, `tools/media/audio_crc.fi`). Size mpeg: 90.3 KB release-fast / 148.7 KB release-safe. Regenerate the overlay after every change to `ton/mp3_vec.fi`.
G4b (Opus + AAC): Opus (SILK+CELT, lifted from Certus, 29 modules in `lib/media/audio/opus/`) decodes Ogg-Opus and WebM-Opus through `audio.opus_src` (`audio.ogg_index` packet index, `audio.pktplay` generic packet player with preroll seek, webm DiscardPadding trims the end). Against ffmpeg `-c:a libopus`: SNR 66-71 dB (i16 fixed-point vs float), same length, seek ok (200 ms preroll), fuzz 2400 runs 0 crashes. wasm32-browser: opus 130 KB release-fast / 354 KB release-safe, aac 73 KB / 186 KB. `mp4a` channels/rate now come from the ASC.
G4c: AAC-LC (`lib/media/audio/aac/`: aac_state, aac_bits, aac_huff, aac_win, aac_init, aac_sect, aac_spec, aac_dequant, aac_stereo, aac_tns, aac_fb, aac_frame, aac_tables; `audio.aac_src` M4A via demux and ADTS) is registered in `register_all`. Fixes: PNS noise uses ffmpeg's LCG (state 0x1f2e3d4c, `*1664525+1013904223`, clip -100..155), M4A priming lead is rounded. Against ffmpeg `aac`: SNR 79-83 dB (decoder output is i16), same length for M4A and ADTS, seek exact without PNS, fuzz 2400 runs 0 crashes. wasm32-browser output equals native. `audio.sinkplay` (`sp_open/sp_start|sp_attach/sp_pump/sp_pause/sp_seek_ms/sp_position_ms`) pumps an AudioSource into `audio.sink` (S16, 1-2 channels) and drives `media.clock` (latency from the sink's free space); test 6412 (file sink). Real PulseAudio playback not tested on the server (no sound daemon).
Open: real PulseAudio playback test, WebAudio on a real sound card/Firefox/Safari.

## Lazy fonts + DOCX image decoders (2026-11-01)

- `docview.facestore` (`face_ptr`, `face_len`, `FACE_COUNT`) is the one place PDF (`pfont.fonthold_load_mem`) and DOCX (`dx_fonts.fonts_init`) get the 11 substitute faces. Native links `pdffonts_data` (unchanged bytes). The web overlay `lib/@web/docview/facestore.fi` copies a face into the wasm heap on first use through `plat.webfaces` (`firn_web_face_size/read`); the 364 KB data table is not linked into the module.
- Host: `demos/webdemo/webfaces.js` (loaded by `firn.js`, stubs return 0 without it) reads `pdffonts.pack` (generated by `tools/docview/gen_facepack.py` from `pdffonts_data.fi`; `run_lazyfaces.sh` fails when it is stale). Pack URL: `data-faces` or `?faces=`; `data-faces-prefetch="yes"` starts the fetch at page start, otherwise a synchronous XHR happens at the first PDF/DOCX open (once for both).
- No pack: PDF opens and draws without text, DOCX refuses to open (`dx_fonts.fonts_any`), no hang.
- Apps opt in: `kitview.view_set_doc_installer(v, kpdocs.install_pdf_docx)` (or `install_pdf` / `install_docx`); default `install_none`. DOCX images: `dx_imgdec` hook, provider `dx_imgfui.install_images()` (png/jpeg/webp/gif); without it images are skipped. `kpdocs.install_docx` installs both.
- `media.video.h264.picture` renamed `h264pic` (module names are global; PDF `image.picture` clashed in one program).
- Sizes (wasm32-browser, whole module): kitview + PDF + DOCX (`kpview_wasm_office`) 1 495 KB fast / 3 140 KB safe, with fonts linked in 1 857 KB / 3 639 KB. DOCX probe 899 KB -> 540 KB fast (fonts lazy), 366 KB without image decoders; safe 1.68 MB -> 1.30 MB / 0.68 MB.
- Checks: `bash tools/docview/run_lazyfaces.sh` (Chromium, 17 checks: pack not fetched at startup, fetched once, PDF/DOCX page hash = native, embedded build identical, prefetch, missing pack, wasm `micros()` clock for the PDF time limit), test 6416.

## Status G3 ODT (2026-11-01)

- ODT reuses the DOCX model/layout/painter: loader modules `lib/docview/office/od_*` fill `dx_model.Docx`, `dx_ops` holds the shared opener (`open_with(p, n, LoadFn)`, `view_ops(open)`), `od_open.odt_install_lazy()` registers KIND_ODT as "odt.native" (`kpdocs.install_odt` / `install_pdf_docx_odt`).
- Modules: od_units (lengths/colors), od_style (style:style -> `dx_style.Styles`, cell/column/row/table styles), od_list (list styles, labels 1/a/A/i/I, display-levels), od_inline (spans, tabs, spaces, frames with images, page-number/page-count fields), od_body (paragraphs, headings, lists), od_table (colspan, rowspan via covered cells, repeated rows/cols, header rows), od_page (page layout, header/footer of the first master page), od_load, od_open, od_ctx.
- `dx_style.style_find` now returns the LAST match (content.xml automatic styles shadow styles.xml); `dx_style.style_add` added; `dx_runs` holds the run emitters shared by DOCX and ODT.
- Checks: test 6417_docview_odt, `tools/docview/odt_fixtures.py <dir>` (6 hand-written ODTs), `odtmain` (`firnc -o odt tools/docview/odtmain.fi`; `odt i|t|b|r file`), `odt_fuzz.py <odt-bin> <fixture-dir> <runs>` (600 runs, 0 crashes, 0 hangs).
- Gaps: text boxes inline only, frames not floated, multiple master pages/section switching, header-left/first, tracked changes, ods/odp (not routed to ODT). PPTX opener not built yet.

## Status G3 XLSX (2026-11-01)

- XLSX reuses the DOCX model: one section per visible sheet (page width grows to the column widths, A4 landscape minimum, 720 tw margins), sheet name as bold heading, one table per sheet (gridlines as light-grey table borders unless `showGridLines=0`). `xl_open.xlsx_install_lazy()` registers KIND_XLSX as "xlsx.native" (`kpdocs.install_xlsx` / `install_pdf_office`).
- Modules `lib/docview/office/xl_*`: xl_pool (string pool), xl_sst (shared strings, rich text flattened), xl_color (rgb/indexed/theme + tint), xl_style (numFmts, fonts, fills, borders, cellXfs), xl_numfmt/xl_fmtscan/xl_fmtnum/xl_fmtdate/xl_general/xl_digits/xl_date (number and date format engine: sections, `0 # ? , % E+`, quoted/escaped literals, `[$X]`, date tokens, AM/PM, `[h]` elapsed, 1904 system), xl_ref (A1 refs, f64 parse), xl_sheet (extents, cols, hidden, merges, row/col defaults), xl_cellval, xl_cellout, xl_build (rows, colspan, rowspan with continuation cells), xl_load, xl_open.
- Limits: 256 columns, 20000 rows, 400000 cells, 64 sheets. Hidden sheets/rows/cols skipped. All visible sheets are laid out in order (no sheet picker yet).
- Checks: test 6418_docview_xlsx, `tools/docview/xlsx_fixtures.py <dir>` (openpyxl: basic, wide, formats), `xlsxmain` (`xlsx i|t|b|r file`), `xlsx_fuzz.py <bin> <dir> <runs>` (800 runs, 0 crashes).
- Gaps: PPTX not built; fractions (`# ?/?`), conditional sections `[>100]`, sub-second `.0`, images/charts/drawings, cell comments, frozen panes, repeated print titles, vertical alignment, rotated text, theme fonts; non-wrapped text wraps inside the cell instead of overflowing.

## Status G3 PPTX

- `lib/docview/office/pp_*.fi`: one Sect per slide (sldSz), background float, master/layout shapes behind, slide shapes as REL_PAGE floats on one anchor paragraph.
- Placeholders inherit geometry, fill, bodyPr and text styles from layout and master (title/body/other); lstStyle chain down to defaultTextStyle; bullets (char, autonum), fontScale, anchor, insets.
- Shapes: sp (fill, outline), lines, groups (child transform), pictures, tables (spans, fills, borders, default Medium Style 2 look). Ellipse and roundRect geometry (fill, outline, adj), two-stop linear gradients (vertical/horizontal), picture srcRect crop (`dx_shape.fi`, Prim.a = geo | grad<<4). Not done: other preset geometries/curves, charts, SmartArt, notes, rotation, multi-stop/diagonal gradients.
- Test 6419, fixtures `tools/docview/pptx_fixtures.py`, fuzz `pptx_fuzz.py`, pixel check `pptx_pixcheck.py <exe> <basic.pptx>` (picture colour, crop, ellipse, gradient, rounded rect).

- ODT: anchored (page/paragraph) `draw:text-box` frames become floats (`od_body.frame_float`); XLSX: fraction formats (`# ?/?`, `# ??/??`, fixed denominators, ids 12/13) in `xl_fmtfrac.fi`, test 6420.

- PDF text fill with patterns (axial/radial/tiling, Tj/TJ) goes through `prast.pr_raster_to_mask` + `pattern_paint`. FontFile3/FontFile2 in an OpenType (OTTO) container: `embfont.sfnt_table` extracts the `CFF ` table. Fixtures: `tools/docview/pdf_otf_fixtures.py` (OTTO simple, OTTO CID, raw CIDFontType0C), `pdf_pattern_fixtures.py` (text_axial, text_tiling); all MAD < 1 except text patterns (glyph advance of the substitute font).
- Sizes now: `kpview_wasm_office` 1 616 KB fast / 3 870 KB safe.
