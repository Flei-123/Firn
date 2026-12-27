const N: usize = 400;

fn main() {
    let mut a: Vec<f64> = Vec::new();
    let mut b: Vec<f64> = Vec::new();
    let mut c: Vec<f64> = Vec::new();
    for i in 0..N * N {
        a.push((i % 7) as f64);
        b.push((i % 11) as f64);
        c.push(0.0);
    }
    for r in 0..N {
        for k in 0..N {
            let av = a[r * N + k];
            for col in 0..N {
                c[r * N + col] += av * b[k * N + col];
            }
        }
    }
    let mut sum = 0.0;
    for value in &c {
        sum += value;
    }
    println!("{}", sum as u64);
}
