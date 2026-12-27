
fn opaque(n: u64) -> u64 {
    std::hint::black_box(n)
}

fn main() {
    let r = 100 / opaque(0);
    println!("survived {r}");
}
