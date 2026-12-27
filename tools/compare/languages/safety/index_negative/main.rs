
fn opaque(n: u64) -> u64 {
    std::hint::black_box(n)
}

fn main() {
    let v: Vec<u64> = vec![7];
    let i = opaque(2) as i64 - 3;
    let r = v[i as usize];
    println!("survived {r}");
}
