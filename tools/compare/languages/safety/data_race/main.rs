
fn main() {
    let mut counter = 0u64;
    std::thread::scope(|s| {
        s.spawn(|| for _ in 0..1000000 { counter += 1; });
        s.spawn(|| for _ in 0..1000000 { counter += 1; });
    });
    let r = counter;
    println!("survived {r}");
}
