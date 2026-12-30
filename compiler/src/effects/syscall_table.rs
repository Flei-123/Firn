// SPDX-License-Identifier: MPL-2.0
//! What a system call reaches, by its x86-64 number (std writes these numbers
//! for every target; `syscalls.rs` translates them). firnc1 keeps the same
//! table in `effectcalls.fi`. A number that is not listed is unresolved.

use super::set::Set;

pub(super) enum Syscall {
    Reaches(Set),
    /// `read`, `write`, ..: depends on the descriptor in the first argument.
    Descriptor,
    /// `mmap`: a file mapping unless the flags say anonymous.
    Mapping,
    Unlisted,
}

/// Flag of `mmap` for memory that no file backs.
pub(super) const MAP_ANONYMOUS: i128 = 0x20;

/// Memory, threads, signals, waiting and releasing an existing descriptor.
const NOTHING: &[i128] = &[
    3, 5, 7, 8, 10, 11, 12, 13, 14, 15, 23, 24, 25, 26, 27, 28, 32, 33, 60, 72, 97, 98, 128, 131, 158, 160, 186,
    202, 203, 204, 213, 218, 231, 232, 233, 270, 271, 273, 281, 290, 291, 292, 302, 319, 334,
];
const DESCRIPTOR: &[i128] = &[0, 1, 16, 17, 18, 19, 20];
const FS: &[i128] = &[
    2, 4, 6, 21, 40, 73, 74, 75, 76, 77, 78, 82, 83, 84, 85, 86, 87, 88, 89, 90, 91, 92, 93, 94, 95, 132, 133, 137,
    138, 161, 162, 165, 166, 188, 189, 190, 191, 192, 193, 194, 195, 196, 197, 198, 199, 217, 221, 235, 253, 254,
    257, 258, 260, 262, 263, 264, 265, 266, 267, 268, 269, 280, 285, 294, 316, 326, 332, 437, 439,
];
const NET: &[i128] = &[41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 288, 299, 307];
const CLOCK: &[i128] = &[35, 36, 37, 38, 96, 201, 222, 223, 224, 225, 226, 227, 228, 229, 230, 283, 286, 287];
const RANDOM: &[i128] = &[318];
const PROCESS: &[i128] = &[
    22, 39, 56, 57, 58, 59, 61, 62, 80, 81, 101, 102, 104, 105, 106, 107, 108, 109, 110, 111, 112, 117, 119, 121,
    124, 157, 169, 200, 234, 247, 293, 322, 424, 434, 435,
];
const ENV: &[i128] = &[63, 79, 99];
const MMAP: i128 = 9;

pub(super) fn syscall(nr: i128) -> Syscall {
    const RESOURCES: [(&[i128], Set); 6] = [
        (FS, Set::FS),
        (NET, Set::NET),
        (CLOCK, Set::CLOCK),
        (RANDOM, Set::RANDOM),
        (PROCESS, Set::PROCESS),
        (ENV, Set::ENV),
    ];
    if nr == MMAP {
        return Syscall::Mapping;
    }
    if NOTHING.contains(&nr) {
        return Syscall::Reaches(Set::NOTHING);
    }
    if DESCRIPTOR.contains(&nr) {
        return Syscall::Descriptor;
    }
    match RESOURCES.iter().find(|(list, _)| list.contains(&nr)) {
        Some((_, set)) => Syscall::Reaches(*set),
        None => Syscall::Unlisted,
    }
}
