fn main() {
    let mut sum: u64 = 0;
    for _ in 0..20 {
        let data = std::fs::read("data.txt").expect("data.txt");
        let mut value: u64 = 0;
        for &c in &data {
            if c == b'\n' {
                sum += value;
                value = 0;
            } else {
                value = value * 10 + (c - 48) as u64;
            }
        }
    }
    println!("{sum}");
}
