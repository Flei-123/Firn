# Language probes

One small program per decided language feature, grouped by area in `*.probe` files. They are the executable form of
`docs/design/language-wave-25.md` and answer one question: does the feature work as decided, in which compiler?

    python3 tools/langprobe/langprobe.py <firnc0|firnc1> [area|probe ...]   # score with the reason for every miss
    python3 tools/langprobe/langprobe.py <compiler> --gate --quiet          # fails when a probe of green.txt is red
    python3 tools/langprobe/langprobe.py <compiler> --update                # add newly green probes to green.txt

`green.txt` lists the probes that work in BOTH compilers and only grows. Before adding one, run it with firnc1, too.

## Format

    === name
    <main.fi>
    --- out            expected stdout (trailing newlines ignored)
    --- err            every line must occur in stderr
    --- exit 101       expected exit code, default 0
    --- reject text    the compiler must refuse the program and its message must contain the text
    --- flags --x      extra compiler flags
    --- file bank.fi   another module next to main.fi

A probe shows one feature and uses only features that already work otherwise. Change a probe only together with the
design page: the probe is the contract between the people who build the feature in the two compilers.
