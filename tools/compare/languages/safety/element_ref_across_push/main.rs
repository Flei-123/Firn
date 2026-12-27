
fn main() {
    let mut v: Vec<u64> = vec![7];
    let p = &v[0];
    for i in 0..100000 {
        v.push(i);
    }
    let r = *p;
    println!("survived {r}");
}
