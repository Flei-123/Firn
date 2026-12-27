use std::hint::black_box;

fn main() {
    let mut text: Vec<u8> = Vec::new();
    let mut x: u32 = 7;
    for _ in 0..4_000_000 {
        x = x.wrapping_mul(1664525).wrapping_add(1013904223);
        let r = (x >> 16) % 32;
        text.push(if r < 26 { 97 + r as u8 } else if r < 30 { b' ' } else { b'\n' });
    }
    let mut words: u64 = 0;
    let mut lines: u64 = 0;
    for _ in 0..10 {
        let data = black_box(&text);
        let mut in_word = false;
        let mut k = 0;
        while k < data.len() {
            let c = data[k];
            if c == b'\n' {
                lines += 1;
            }
            if c == b' ' || c == b'\n' {
                in_word = false;
            } else if !in_word {
                in_word = true;
                words += 1;
            }
            k += 1;
        }
    }
    println!("{words} {lines}");
}
