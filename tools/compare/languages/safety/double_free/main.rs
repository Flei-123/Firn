
fn main() {
    let v: Vec<u64> = vec![7];
    drop(v);
    drop(v);
    let r = 1;
    println!("survived {r}");
}
