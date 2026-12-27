use std::hint::black_box;

fn main() {
    let mut v: Vec<i64> = Vec::new();
    let mut k: i64 = 0;
    while k < 1_000_000 {
        v.push(k * 3 + 1);
        k += 1;
    }
    let mut total: i64 = 0;
    for pass in 0..100i64 {
        let data = black_box(&v);
        let mut i = 0;
        while i < data.len() {
            total += data[i] ^ pass;
            i += 1;
        }
    }
    println!("{total}");
}
