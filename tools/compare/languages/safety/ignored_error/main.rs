
fn step() -> Result<u64, String> {
    Err("failed".into())
}

fn main() {
    step();
    let r = 1;
    println!("survived {r}");
}
