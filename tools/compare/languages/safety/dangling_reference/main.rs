
fn leak() -> &'static u64 {
    let x = 5u64;
    &x
}

fn main() {
    let r = *leak();
    println!("survived {r}");
}
