# tools/soak/rss_floor.awk -- lowest RSS (column 4) of the first and of the second half of a soak table.
# The heap breathes by one 256 KiB segment between collections, so two single samples differ by a
# segment without any leak. A leak lifts the floor.
!/^#/ { rss[++n] = $4 }
END {
    if (n < 2) exit
    half = int(n / 2)
    for (i = 1; i <= n; i++) {
        h = i > half
        if (!(h in low) || rss[i] < low[h]) low[h] = rss[i]
    }
    print low[0], low[1]
}
