# compiler/src/win_seam

Parts of the Windows system seam (Firn source appended to the text in `../win_seam.rs`).

- `filemap.rs`: file mappings (`mmap` of a descriptor, `munmap` of a view). Caller: the seam dispatcher.
  Gates: `tools/fui/fontfile_gate.sh`, `tools/fui/ram_gate.sh` (Windows half).
