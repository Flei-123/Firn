// SPDX-License-Identifier: MPL-2.0
//! Tokens as bytes: five to six per token instead of 64 in memory.

use super::codec::{Reader, Writer};
use crate::diag::Span;
use crate::fx::{HashMap, HashSet};
use crate::lexer::{TokKind, Token};
use crate::strings::{LitKind, LitValue};

/// Every word and name once; tokens hold their number.
#[derive(Default)]
pub(super) struct Words {
    numbers: HashMap<String, u32>,
    pub list: Vec<String>,
}

impl Words {
    pub fn number_of(&mut self, word: &str) -> u32 {
        if let Some(n) = self.numbers.get(word) {
            return *n;
        }
        let n = self.list.len() as u32;
        self.numbers.insert(word.to_string(), n);
        self.list.push(word.to_string());
        n
    }
}

/// The kinds that carry nothing: their code is their place in this list.
macro_rules! plain_kinds {
    ($($kind:ident)*) => {
        #[derive(Clone, Copy)]
        #[repr(u8)]
        enum Plain { $($kind),* }

        const PLAIN: &[TokKind] = &[$(TokKind::$kind),*];

        fn plain_code(kind: &TokKind) -> Option<u8> {
            match kind {
                $(TokKind::$kind => Some(Plain::$kind as u8),)*
                _ => None,
            }
        }
    };
}

plain_kinds! {
    KwFn KwLet KwVar KwIf KwElse KwWhile KwReturn KwStruct KwConst KwStatic KwProfile KwAs KwMut KwTrue KwFalse
    KwSyscall KwExtern KwBreak KwContinue KwDefer KwErrDefer KwComptime KwFor KwIn KwImport KwExport KwEnum KwMatch
    KwError KwTry KwCatch LParen RParen LBrace RBrace LBracket RBracket Comma Colon Semi Dot DotDot At Arrow Assign
    Plus Minus Star Slash Percent Amp Pipe Caret Hash Question QuestionQuestion Shl Shr AndAnd OrOr Not Tilde
    PlusEq MinusEq StarEq SlashEq PercentEq AmpEq PipeEq CaretEq ShlEq ShrEq PlusPlus MinusMinus PlusPercent
    MinusPercent StarPercent PlusPipe MinusPipe StarPipe EqEq NotEq Lt Le Gt Ge PassedBody Eof
}

const IDENT: u8 = 0x60;
const INT: u8 = 0x61;
const FLOAT: u8 = 0x62;
const FLOAT32: u8 = 0x63;
const TEXT: u8 = 0x64;
const INTERPOLATION: u8 = 0x65;
/// Added to the code of a number written as `'x'`.
const CHARACTER: u8 = 0x80;

const LITERALS: [LitKind; 3] = [LitKind::Bytes, LitKind::Str, LitKind::Str16];

fn write_kind(kind: &TokKind, flag: u8, words: &mut Words, out: &mut Writer) {
    if let Some(code) = plain_code(kind) {
        return out.byte(code | flag);
    }
    match kind {
        TokKind::Ident(word) => {
            out.byte(IDENT | flag);
            out.number(words.number_of(word).into());
        }
        TokKind::Int(n) => {
            out.byte(INT | flag);
            out.number(*n as u64);
            out.signed((*n >> 64) as i64);
        }
        TokKind::Float(double, single) => {
            out.byte(FLOAT | flag);
            out.number(*double);
            out.number((*single).into());
        }
        TokKind::FloatF32(single) => {
            out.byte(FLOAT32 | flag);
            out.number((*single).into());
        }
        TokKind::Str(literal, value) => {
            out.byte(TEXT | flag);
            out.byte(LITERALS.iter().position(|l| l == literal).unwrap_or(0) as u8);
            write_literal(value, out);
        }
        TokKind::FStr(text) => {
            out.byte(INTERPOLATION | flag);
            out.text(text);
        }
        _ => unreachable!("a kind without payload is missing in plain_kinds"),
    }
}

fn write_literal(value: &LitValue, out: &mut Writer) {
    match value {
        LitValue::Octets(bytes) => out.raw(bytes),
        LitValue::Units(units) => {
            out.length(units.len());
            units.iter().for_each(|&u| out.number(u.into()));
        }
    }
}

fn read_kind(code: u8, words: &[String], r: &mut Reader) -> Option<TokKind> {
    Some(match code {
        IDENT => TokKind::Ident(words.get(r.length()?)?.clone()),
        INT => {
            let low = r.number()?;
            TokKind::Int(i128::from(r.signed()?) << 64 | i128::from(low))
        }
        FLOAT => TokKind::Float(r.number()?, r.small()?),
        FLOAT32 => TokKind::FloatF32(r.small()?),
        TEXT => {
            let literal = *LITERALS.get(usize::from(r.byte()?))?;
            let value = match literal {
                LitKind::Str16 => LitValue::Units(r.list(|r| u16::try_from(r.number()?).ok())?),
                _ => LitValue::Octets(r.raw()?.to_vec()),
            };
            TokKind::Str(literal, value)
        }
        INTERPOLATION => TokKind::FStr(r.text()?.to_string()),
        plain => PLAIN.get(usize::from(plain))?.clone(),
    })
}

/// Lines count from `first_line`, so moving a declaration changes no byte.
pub(super) fn write(toks: &[Token], first_line: u32, words: &mut Words, out: &mut Writer) {
    let mut line = first_line;
    for t in toks {
        write_kind(&t.kind, if t.char_literal { CHARACTER } else { 0 }, words, out);
        out.signed(i64::from(t.span.line) - i64::from(line));
        out.number(t.span.col.into());
        out.number(t.span.len.into());
        line = t.span.line;
    }
}

pub(super) fn read(bytes: &[u8], file: u32, first_line: u32, words: &[String], out: &mut Vec<Token>) -> Option<()> {
    let mut r = Reader::new(bytes);
    let mut line = i64::from(first_line);
    while !r.at_end() {
        let code = r.byte()?;
        let kind = read_kind(code & !CHARACTER, words, &mut r)?;
        line += r.signed()?;
        let span = Span { file, line: u32::try_from(line).ok()?, col: r.small()?, len: r.small()? };
        out.push(Token { kind, span, char_literal: code & CHARACTER != 0 });
    }
    Some(())
}

/// Do these tokens name one of `words`, or does `in_text` accept an interpolated text?
pub(super) fn mention(bytes: &[u8], words: &HashSet<u32>, in_text: &dyn Fn(&str) -> bool) -> Option<bool> {
    let mut r = Reader::new(bytes);
    while !r.at_end() {
        let found = match r.byte()? & !CHARACTER {
            IDENT => words.contains(&r.small()?),
            INTERPOLATION => in_text(r.text()?),
            code => read_kind(code, &[], &mut r).map(|_| false)?,
        };
        if found {
            return Some(true);
        }
        // line, column, length
        (r.signed()?, r.small()?, r.small()?);
    }
    Some(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diag::Diags;

    #[test]
    fn tokens_come_back_unchanged() {
        let text = /* english: ok (non-ASCII test data) */ "fn a(x: i32) -> str {\n  let c = 'x' + 0xffff_ffff_ffff_ffff_ff - 1.5 + 2f\n\
            \n  x +%= 1 ?? b\"\\x00\\xff\" u\"grün\"\n  return f\"{x} {c}\"\n}\n";
        let toks = crate::lexer::lex_file(text, 7, &mut Diags::new("test", text));
        let (mut words, mut out, mut back) = (Words::default(), Writer::default(), Vec::new());
        write(&toks, 100, &mut words, &mut out);
        read(&out.bytes, 7, 100, &words.list, &mut back).unwrap();
        let view = |t: &Token| (t.kind.clone(), t.span, t.char_literal);
        assert_eq!(toks.iter().map(view).collect::<Vec<_>>(), back.iter().map(view).collect::<Vec<_>>());
    }

    #[test]
    fn a_mention_is_found_everywhere() {
        let text = "fn a() { let b = 1.5 + 'x' + \"d\" return f\"{c} e\" }";
        let toks = crate::lexer::lex_file(text, 0, &mut Diags::new("test", text));
        let (mut words, mut out) = (Words::default(), Writer::default());
        write(&toks, 1, &mut words, &mut out);
        let finds = |name: &str| {
            let numbers = words.list.iter().position(|w| w == name).map(|n| n as u32).into_iter().collect();
            mention(&out.bytes, &numbers, &|text| super::super::names::is_in_text(text, name)).unwrap()
        };
        assert!(finds("a") && finds("b") && finds("c"));
        assert!(!finds("d") && !finds("x"));
    }

    #[test]
    fn the_place_in_the_file_does_not_matter() {
        let bytes = |text: &str, line: u32| {
            let toks = crate::lexer::lex_file(text, 0, &mut Diags::new("test", text));
            let mut out = Writer::default();
            write(&toks[..toks.len() - 1], line, &mut Words::default(), &mut out);
            out.bytes
        };
        assert_eq!(bytes("fn a() {\n}", 1), bytes("\n\n\nfn a() {\n}", 4));
        assert_ne!(bytes("fn a() {\n}", 1), bytes("fn a() {\n\n}", 1));
    }
}
