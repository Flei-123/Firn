// SPDX-License-Identifier: MPL-2.0
//! `.uleb128` for the integrated assemblers (x86-64 and AArch64): a number, or
//! the distance `A - B` of two labels of one section (the stack table of
//! `panic_stack/`). The distance is only known after layout, so the encoded
//! length starts at one octet and grows until the layout is stable.

use crate::fx::HashMap;

#[derive(Clone, Debug)]
pub(crate) enum Uleb {
    Const(u64),
    Distance { to: String, from: String },
}

pub(crate) fn parse(text: &str) -> Result<Uleb, String> {
    let text = text.trim();
    if let Ok(v) = text.parse::<u64>() {
        return Ok(Uleb::Const(v));
    }
    let (to, from) = text.split_once(" - ").ok_or_else(|| format!("unsupported .uleb128 '{}'", text))?;
    Ok(Uleb::Distance { to: to.trim().to_string(), from: from.trim().to_string() })
}

impl Uleb {
    /// `labels` maps a name to (section, offset).
    pub(crate) fn value<K>(&self, labels: &HashMap<K, (usize, u64)>) -> Result<u64, String>
    where
        K: std::borrow::Borrow<str> + std::hash::Hash + Eq,
    {
        match self {
            Uleb::Const(v) => Ok(*v),
            Uleb::Distance { to, from } => {
                let at = |n: &String| labels.get(n.as_str()).copied().ok_or_else(|| format!("unknown label '{}'", n));
                let ((ts, to), (fs, from)) = (at(to)?, at(from)?);
                if ts != fs || to < from {
                    return Err("'.uleb128 A - B' needs B before A in one section".to_string());
                }
                Ok(to - from)
            }
        }
    }
}

pub(crate) fn len_of(mut v: u64) -> u8 {
    let mut n = 1;
    while v >= 0x80 {
        v >>= 7;
        n += 1;
    }
    n
}

/// Exactly `len` octets; a longer form than needed is padded with
/// continuation octets, which every reader accepts.
pub(crate) fn encode(mut v: u64, len: u8, out: &mut Vec<u8>) {
    for i in 0..len {
        let more = if i + 1 < len { 0x80 } else { 0 };
        out.push((v & 0x7f) as u8 | more);
        v >>= 7;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_padded_number_reads_back() {
        let mut out = Vec::new();
        encode(5, 3, &mut out);
        assert_eq!(out, [0x85, 0x80, 0x00]);
        assert_eq!((len_of(0), len_of(127), len_of(128)), (1, 1, 2));
    }

    #[test]
    fn a_distance_needs_both_labels() {
        let mut labels = HashMap::default();
        labels.insert("a".to_string(), (0, 4));
        labels.insert("b".to_string(), (0, 200));
        assert_eq!(parse("b - a").unwrap().value(&labels), Ok(196));
        assert!(parse("c - a").unwrap().value(&labels).is_err());
        assert!(parse("a - b").unwrap().value(&labels).is_err());
    }
}
