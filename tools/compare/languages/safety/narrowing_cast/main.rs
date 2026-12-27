
fn opaque(n: u64) -> u64 {
    std::hint::black_box(n)
}

fn main() {
    let r = opaque(300) as u8;
    println!("survived {r}");
}
