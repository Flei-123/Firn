use std::hint::black_box;

fn main() {
    let mut doc: Vec<u8> = Vec::new();
    doc.extend_from_slice(b"[");
    for _ in 0..40000 {
        doc.extend_from_slice(b"{\"id\":12345,\"name\":\"item \\\"x\\\"\",\"ok\":true,\"tags\":[1,2,3],\"v\":null},");
    }
    doc.extend_from_slice(b"{}]");
    let mut tokens: u64 = 0;
    let mut deepest: u64 = 0;
    for _ in 0..5 {
        let d = black_box(&doc);
        let mut depth: u64 = 0;
        let mut k = 0;
        while k < d.len() {
            let c = d[k];
            if c == b'"' {
                k += 1;
                while d[k] != b'"' {
                    if d[k] == b'\\' {
                        k += 1;
                    }
                    k += 1;
                }
                k += 1;
                tokens += 1;
            } else if c.is_ascii_digit() {
                while d[k].is_ascii_digit() {
                    k += 1;
                }
                tokens += 1;
            } else if c.is_ascii_lowercase() {
                while d[k].is_ascii_lowercase() {
                    k += 1;
                }
                tokens += 1;
            } else {
                if c == b'{' || c == b'[' {
                    depth += 1;
                    if depth > deepest {
                        deepest = depth;
                    }
                } else if c == b'}' || c == b']' {
                    depth -= 1;
                }
                tokens += 1;
                k += 1;
            }
        }
    }
    println!("{}", tokens * 7 + deepest);
}
