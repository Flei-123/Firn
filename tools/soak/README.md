# tools/soak

Shared helpers of the memory soak gates.

- `rss_floor.awk`: RSS floor of the first and the second half of a soak table (`t_ms rounds x rss_kib ...`).
  Used by `tools/css/gc_style.sh`, `tools/html/gc_tree.sh` and `tools/layout/gc_layout.sh`.
