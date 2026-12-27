
fn opaque(n: u64) -> u64 {
    std::hint::black_box(n)
}

fn main() {
    let r = 1u32 << opaque(40) as u32;
    println!("survived {r}");
}
