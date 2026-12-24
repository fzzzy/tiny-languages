//! Declarative R7RS-small Scheme parser powered by `arbeto`.

use crate::ast::{Datum, DatumKind};
use arbeto::{Grammar, Span, SyntaxNode};
use std::fmt;
use std::ops::Range;
use std::sync::OnceLock;

mod generated {
    include!(concat!(env!("OUT_DIR"), "/parser.rs"));

    pub mod cons {
        include!(concat!(env!("OUT_DIR"), "/cons.rs"));
    }

    pub mod dotted {
        include!(concat!(env!("OUT_DIR"), "/dotted.rs"));
    }
}

/// The R7RS-small Scheme grammar source, compiled once and cached.
pub const GRAMMAR_SOURCE: &str = include_str!("tiny_scheme.arbeto");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub message: String,
    pub range: Range<usize>,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "parse error at bytes {}..{}: {}",
            self.range.start, self.range.end, self.message
        )
    }
}

impl std::error::Error for ParseError {}

/// Return the compiled `arbeto` R7RS-small Scheme grammar.
pub fn compiled_grammar() -> &'static Grammar<'static> {
    static GRAMMAR: OnceLock<Grammar<'static>> = OnceLock::new();
    GRAMMAR.get_or_init(|| {
        Grammar::compile(GRAMMAR_SOURCE)
            .expect("grammar source should compile and validate cleanly")
    })
}

/// Parse zero or more top-level Scheme datums.
pub fn parse_program(source: &str) -> Result<Vec<Datum>, ParseError> {
    let parsed = generated::parse(source, 0)
        .or_else(|_| compiled_grammar().parser().parse("program", source, 0))
        .map_err(from_grammar_error)?;
    parsed
        .matched()
        .expect("matched root node")
        .children()
        .filter(|c| c.is_rule("datum"))
        .map(lower_datum)
        .collect()
}

fn from_grammar_error(err: arbeto::ParseError<'_>) -> ParseError {
    let parts: Vec<String> = err.expected.iter().map(ToString::to_string).collect();
    let expected = format!("expected {}", parts.join(", "));
    ParseError {
        message: expected,
        range: err.span.start..err.span.end,
    }
}

fn err_at(span: Span, msg: impl Into<String>) -> ParseError {
    ParseError {
        message: msg.into(),
        range: span.start..span.end,
    }
}

fn req_binding<'t, 'g, 's>(node: SyntaxNode<'t, 'g, 's>, binding: &str) -> SyntaxNode<'t, 'g, 's> {
    node.child_by_binding(binding)
        .expect("grammar guarantees required binding")
}

fn req_rule<'t, 'g, 's>(node: SyntaxNode<'t, 'g, 's>, rule: &str) -> SyntaxNode<'t, 'g, 's> {
    node.child_by_rule(rule)
        .expect("grammar guarantees required rule")
}

fn wrap_tagged_list(tag: &str, inner: Datum, range: Range<usize>) -> Datum {
    let sym = Datum {
        kind: DatumKind::Symbol(tag.into()),
        range: range.start..(range.start + 1).min(range.end),
    };
    let nil = Datum {
        kind: DatumKind::Nil,
        range: range.end..range.end,
    };
    let tail = Datum {
        kind: DatumKind::Cons(Box::new(inner), Box::new(nil)),
        range: range.clone(),
    };
    Datum {
        kind: DatumKind::Cons(Box::new(sym), Box::new(tail)),
        range,
    }
}

fn unescape_scheme_string(raw: &str) -> String {
    let inner = &raw[1..raw.len() - 1];
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('a') => out.push('\x07'),
                Some('b') => out.push('\x08'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('"') => out.push('"'),
                Some('|') => out.push('|'),
                Some('\\') => out.push('\\'),
                Some('x') => {
                    let mut hex = String::new();
                    for hc in chars.by_ref() {
                        if hc == ';' {
                            break;
                        }
                        hex.push(hc);
                    }
                    if let Ok(cp) = u32::from_str_radix(&hex, 16)
                        && let Some(ch) = char::from_u32(cp)
                    {
                        out.push(ch);
                    }
                }
                Some(other) => out.push(other),
                None => unreachable!("grammar guarantees escaped char inside string"),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn parse_char_literal(raw: &str, span: Span) -> Result<char, ParseError> {
    let body = &raw[2..]; // strip `#\`
    match body {
        "alarm" => return Ok('\x07'),
        "backspace" => return Ok('\x08'),
        "delete" => return Ok('\x7f'),
        "escape" => return Ok('\x1b'),
        "newline" => return Ok('\n'),
        "null" => return Ok('\0'),
        "return" => return Ok('\r'),
        "space" => return Ok(' '),
        "tab" => return Ok('\t'),
        _ => {}
    }
    if let Some(hex) = body.strip_prefix('x')
        && !hex.is_empty()
        && hex.chars().all(|c| c.is_ascii_hexdigit())
    {
        let cp = u32::from_str_radix(hex, 16)
            .ok()
            .and_then(char::from_u32)
            .ok_or_else(|| err_at(span, format!("invalid Unicode char literal '{raw}'")))?;
        return Ok(cp);
    }
    Ok(body
        .chars()
        .next()
        .expect("grammar guarantees non-empty char literal"))
}

fn lower_datum(node: SyntaxNode<'_, '_, '_>) -> Result<Datum, ParseError> {
    let range = node.span().start..node.span().end;
    match node.element().alternative_name {
        Some("quote") => {
            let q = req_rule(node, "quote-datum");
            let inner = lower_datum(req_binding(q, "inner"))?;
            Ok(wrap_tagged_list("quote", inner, range))
        }
        Some("quasiquote") => {
            let q = req_rule(node, "quasiquote-datum");
            let inner = lower_datum(req_binding(q, "inner"))?;
            Ok(wrap_tagged_list("quasiquote", inner, range))
        }
        Some("unquote") => {
            let q = req_rule(node, "unquote-datum");
            let inner = lower_datum(req_binding(q, "inner"))?;
            Ok(wrap_tagged_list("unquote", inner, range))
        }
        Some("unquote_splicing") => {
            let q = req_rule(node, "unquote-splicing-datum");
            let inner = lower_datum(req_binding(q, "inner"))?;
            Ok(wrap_tagged_list("unquote-splicing", inner, range))
        }
        Some("bytevector") => {
            let bv = req_rule(node, "bytevector-datum");
            let mut bytes = Vec::new();
            for item_node in bv.children_by_binding("items") {
                let d = lower_datum(item_node)?;
                match d.kind {
                    DatumKind::Int(n) if (0..=255).contains(&n) => bytes.push(n as u8),
                    _ => {
                        return Err(err_at(
                            item_node.span(),
                            "bytevector literal elements must be integers in 0..=255",
                        ));
                    }
                }
            }
            Ok(Datum {
                kind: DatumKind::Bytevector(bytes),
                range,
            })
        }
        Some("vector") => {
            let v = req_rule(node, "vector-datum");
            let items = v
                .children_by_binding("items")
                .map(lower_datum)
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Datum {
                kind: DatumKind::Vector(items),
                range,
            })
        }
        Some("list") => {
            let lst = req_rule(node, "list-datum");
            match lst.element().alternative_name {
                Some("nil") => Ok(Datum {
                    kind: DatumKind::Nil,
                    range,
                }),
                Some("cons") => {
                    let list = generated::cons::Bindings::cast(lst).expect("matched #cons");
                    let elems = std::iter::once(list.first())
                        .chain(list.rest())
                        .map(lower_datum)
                        .collect::<Result<Vec<_>, _>>()?;
                    let mut acc = if let Some(tail) = list.tail() {
                        let dotted =
                            generated::dotted::Bindings::cast(tail).expect("matched dotted-tail");
                        lower_datum(dotted.cdr())?
                    } else {
                        Datum {
                            kind: DatumKind::Nil,
                            range: range.end..range.end,
                        }
                    };
                    for elem in elems.into_iter().rev() {
                        let span = elem.range.start..acc.range.end;
                        acc = Datum {
                            kind: DatumKind::Cons(Box::new(elem), Box::new(acc)),
                            range: span,
                        };
                    }
                    acc.range = range;
                    Ok(acc)
                }
                _ => unreachable!("grammar guarantees valid alternative"),
            }
        }
        Some("char") => {
            let c = req_rule(node, "char-lit");
            Ok(Datum {
                kind: DatumKind::Char(parse_char_literal(c.text(), c.span())?),
                range,
            })
        }
        Some("sharp_num") => {
            let h = req_rule(node, "sharp-num");
            let raw = h.text();
            let num = crate::num::parse_number(raw, 10)
                .ok_or_else(|| err_at(h.span(), format!("invalid numeric literal '{raw}'")))?;
            let kind = if let Some(n) = num.to_i64() {
                DatumKind::Int(n)
            } else {
                DatumKind::NumLit(raw.to_string())
            };
            Ok(Datum { kind, range })
        }
        Some("bool") => {
            let b = req_rule(node, "bool-lit");
            let val = matches!(b.text(), "#t" | "#true");
            Ok(Datum {
                kind: DatumKind::Bool(val),
                range,
            })
        }
        Some("string") => {
            let s = req_rule(node, "string-lit");
            Ok(Datum {
                kind: DatumKind::Str(unescape_scheme_string(s.text())),
                range,
            })
        }
        Some("float") => {
            let f = req_rule(node, "float-lit");
            let val: f64 = f
                .text()
                .parse()
                .expect("grammar guarantees valid f64 literal");
            Ok(Datum {
                kind: DatumKind::Float(val),
                range,
            })
        }
        Some("int") => {
            let i = req_rule(node, "int-lit");
            if let Ok(val) = i.text().parse::<i64>() {
                Ok(Datum {
                    kind: DatumKind::Int(val),
                    range,
                })
            } else {
                Ok(Datum {
                    kind: DatumKind::NumLit(i.text().to_string()),
                    range,
                })
            }
        }
        Some("pipe_symbol") => {
            let ps = req_rule(node, "pipe-symbol");
            Ok(Datum {
                kind: DatumKind::Symbol(unescape_scheme_string(ps.text())),
                range,
            })
        }
        Some("symbol") => {
            let sym = req_rule(node, "symbol");
            let txt = sym.text();
            if let Some(num) = crate::num::parse_number(txt, 10) {
                let kind = if let Some(n) = num.to_i64() {
                    DatumKind::Int(n)
                } else {
                    DatumKind::NumLit(txt.to_string())
                };
                return Ok(Datum { kind, range });
            }
            Ok(Datum {
                kind: DatumKind::Symbol(txt.to_string()),
                range,
            })
        }
        _ => unreachable!("grammar guarantees valid alternative"),
    }
}

#[test]
fn dotted_list_preserves_element_and_tail_ranges() {
    let source = "(a λ . z)";
    let values = parse_program(source).unwrap();
    let DatumKind::Cons(a, rest) = &values[0].kind else {
        panic!("expected list")
    };
    let DatumKind::Cons(second, tail) = &rest.kind else {
        panic!("expected second pair")
    };
    assert_eq!(values[0].range, 0..source.len());
    assert_eq!(&source[a.range.clone()], "a");
    assert_eq!(&source[second.range.clone()], "λ");
    assert_eq!(&source[tail.range.clone()], "z");
}

#[test]
fn generated_program_matches_the_interpreted_tree() {
    let source = include_str!("../examples/sicp_demo.scm");
    let actual = generated::parse(source, 17).unwrap();
    let expected = compiled_grammar()
        .parser()
        .parse("program", source, 17)
        .unwrap();
    assert_eq!(actual.root(), expected.root());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_prefixes_distinguish_numbers_characters_and_the_letter_x() {
        let values = parse_program(r"#x41 #X41 #\x03BB #\x").unwrap();
        let kinds: Vec<_> = values.iter().map(|datum| &datum.kind).collect();
        assert_eq!(
            kinds,
            [
                &DatumKind::Int(65),
                &DatumKind::Int(65),
                &DatumKind::Char('λ'),
                &DatumKind::Char('x')
            ]
        );
        assert_eq!(values[2].range, 10..17);
    }
}
