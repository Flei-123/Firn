
fn main() {
    let mut v: Vec<u64> = vec![7];
    let mut r = 0;
    for x in &v {
        if r < 1000 {
            v.push(*x);
        }
        r += 1;
    }
    println!("survived {r}");
}
