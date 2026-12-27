
fn main() {
    let v: Vec<u64> = vec![7];
    let w = v;
    let r = v[0] + w[0];
    println!("survived {r}");
}
