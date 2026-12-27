fn main() {
    let mut v: Vec<u64> = Vec::new();
    let mut x: u64 = 12345;
    for _ in 0..2_000_000 {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        v.push(x >> 33);
    }
    v.sort();
    let mut sum: u64 = 0;
    for (k, value) in v.iter().enumerate() {
        sum = sum.wrapping_add(value.wrapping_mul(k as u64 + 1));
    }
    println!("{sum}");
}
