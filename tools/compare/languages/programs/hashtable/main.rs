use std::collections::HashMap;

fn main() {
    let mut m: HashMap<u64, u64> = HashMap::new();
    let mut x: u64 = 12345;
    for _ in 0..2_000_000 {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let key = (x >> 33) % 100_000;
        match m.get(&key).copied() {
            Some(n) => m.insert(key, n + 1),
            None => m.insert(key, 1),
        };
    }
    let mut sum: u64 = 0;
    for k in 0..200_000u64 {
        if let Some(n) = m.get(&k) {
            sum += n * (k + 1);
        }
    }
    println!("{sum}");
}
