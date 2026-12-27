
fn opaque(n: u64) -> u64 {
    std::hint::black_box(n)
}

fn main() {
    let r = opaque(100000) as i32 * opaque(100000) as i32;
    println!("survived {r}");
}
