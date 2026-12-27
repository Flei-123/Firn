
fn opaque(n: u64) -> u64 {
    std::hint::black_box(n)
}

fn main() {
    let r = 4294967290u32 + opaque(10) as u32;
    println!("survived {r}");
}
