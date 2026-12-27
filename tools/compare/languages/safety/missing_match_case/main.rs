
enum Shape { Circle, Square }

fn pick(s: Shape) -> u64 {
    match s {
        Shape::Circle => 1,
    }
}

fn main() {
    let r = pick(Shape::Square);
    println!("survived {r}");
}
