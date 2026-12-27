
fn opaque(n: u64) -> u64 {
    std::hint::black_box(n)
}

fn main() {
    let r = opaque(3) - opaque(5);
    println!("survived {r}");
}
