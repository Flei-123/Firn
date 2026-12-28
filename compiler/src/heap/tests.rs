// SPDX-License-Identifier: MPL-2.0
use super::pool::Pool;
use std::alloc::{GlobalAlloc, Layout};
use std::sync::mpsc;

fn layout(bytes: usize) -> Layout {
    Layout::from_size_align(bytes, 8).unwrap()
}

/// Blocks of one thread, freed by another: nobody may see the bytes of a neighbour.
#[test]
fn blocks_keep_their_bytes_across_threads() {
    const ROUNDS: usize = 20_000;
    std::thread::scope(|scope| {
        for seed in 0..8usize {
            let (send, receive) = mpsc::channel::<(usize, usize, u8)>();
            scope.spawn(move || {
                for k in 0..ROUNDS {
                    let bytes = 1 + (k * 7919 + seed * 104_729) % 5000;
                    let mark = (k ^ seed) as u8;
                    // SAFETY: the block has `bytes` bytes and goes to one receiver.
                    let block = unsafe { Pool.alloc(layout(bytes)) };
                    unsafe { block.write_bytes(mark, bytes) };
                    send.send((block as usize, bytes, mark)).unwrap();
                }
            });
            scope.spawn(move || {
                for (block, bytes, mark) in receive {
                    let block = block as *mut u8;
                    // SAFETY: the sender gave the block away.
                    let seen = unsafe { std::slice::from_raw_parts(block, bytes) };
                    assert!(seen.iter().all(|b| *b == mark));
                    unsafe { Pool.dealloc(block, layout(bytes)) };
                }
            });
        }
    });
}

#[test]
fn growing_a_block_keeps_its_content() {
    // SAFETY: every access stays inside the current size of the block.
    unsafe {
        let mut bytes = 1;
        let mut block = Pool.alloc(layout(bytes));
        block.write(1);
        while bytes < 300_000 {
            let grown = bytes * 2;
            block = Pool.realloc(block, layout(bytes), grown);
            for i in bytes..grown {
                block.add(i).write(i as u8 | 1);
            }
            bytes = grown;
            assert!((1..bytes).all(|i| *block.add(i) == i as u8 | 1));
        }
        Pool.dealloc(block, layout(bytes));
    }
}

#[test]
fn zeroed_blocks_are_zero_after_reuse() {
    // SAFETY: the blocks are used within their size.
    unsafe {
        let dirty = Pool.alloc(layout(200));
        dirty.write_bytes(0xff, 200);
        Pool.dealloc(dirty, layout(200));
        let clean = Pool.alloc_zeroed(layout(200));
        assert!((0..200).all(|i| *clean.add(i) == 0));
        Pool.dealloc(clean, layout(200));
    }
}
