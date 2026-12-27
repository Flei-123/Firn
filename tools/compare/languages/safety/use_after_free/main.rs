
fn main() {
    let v: Vec<u64> = vec![7];
    drop(v);
    let r = v[0];
    println!("survived {r}");
}
