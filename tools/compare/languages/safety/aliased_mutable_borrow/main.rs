
fn grow(a: &mut Vec<u64>, b: &mut Vec<u64>) {
    a.push(1);
    b.push(2);
}

fn main() {
    let mut v: Vec<u64> = vec![7];
    grow(&mut v, &mut v);
    let r = v[0];
    println!("survived {r}");
}
