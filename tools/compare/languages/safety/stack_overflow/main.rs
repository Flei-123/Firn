
fn opaque(n: u64) -> u64 {
    std::hint::black_box(n)
}

#[allow(unconditional_recursion)]
fn down(n: u64) -> u64 {
    let pad = std::hint::black_box([n; 64]);
    down(n + 1) + pad[(n % 64) as usize]
}

fn main() {
    let r = down(opaque(3));
    println!("survived {r}");
}
