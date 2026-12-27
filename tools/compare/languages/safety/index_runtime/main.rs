
fn opaque(n: u64) -> u64 {
    std::hint::black_box(n)
}

fn main() {
    let v: Vec<u64> = vec![7];
    let r = v[opaque(10) as usize];
    println!("survived {r}");
}
