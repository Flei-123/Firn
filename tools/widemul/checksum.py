#!/usr/bin/env python3
"""Expected output of tests/8480_mulhi_clz.fi, computed with Python's big integers."""

MASK = (1 << 64) - 1
ROUNDS = 1_000_000


def next_seed(seed):
    return (seed * 6364136223846793005 + 1442695040888963407) & MASK


def main():
    seed, total = 2027, 0
    for turn in range(ROUNDS):
        seed = next_seed(seed)
        a = seed >> (turn % 64)
        seed = next_seed(seed)
        b = seed >> ((turn // 64) % 64)
        total = (total * 31 + ((a * b) >> 64) + 64 - a.bit_length()) & MASK
    print(f"wide ok {total}")


if __name__ == "__main__":
    main()
