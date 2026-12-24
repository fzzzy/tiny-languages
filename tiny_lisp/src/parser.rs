//! Declarative LISP 1.5 S-expression parser powered by `arbeto`.

use crate::ast::{SExpr, SExprKind};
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

/// The LISP 1.5 S-expression grammar source, compiled once and cached.
pub const GRAMMAR_SOURCE: &str = include_str!("tiny_lisp.arbeto");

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

/// Return the compiled `arbeto` LISP 1.5 grammar.
pub fn compiled_grammar() -> &'static Grammar<'static> {
    static GRAMMAR: OnceLock<Grammar<'static>> = OnceLock::new();
    GRAMMAR.get_or_init(|| {
        Grammar::compile(GRAMMAR_SOURCE)
            .expect("grammar source should compile and validate cleanly")
    })
}

/// Parse zero or more top-level S-expressions.
pub fn parse_program(source: &str) -> Result<Vec<SExpr>, ParseError> {
    let parsed = generated::parse(source, 0)
        .or_else(|_| compiled_grammar().parser().parse("program", source, 0))
        .map_err(from_grammar_error)?;
    parsed
        .matched()
        .expect("matched root node")
        .children()
        .filter(|c| c.is_rule("sexpr"))
        .map(lower_sexpr)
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

fn lower_sexpr(node: SyntaxNode<'_, '_, '_>) -> Result<SExpr, ParseError> {
    let range = node.span().start..node.span().end;
    match node.element().alternative_name {
        Some("quote") => {
            let q = req_rule(node, "quote-expr");
            let inner = lower_sexpr(req_binding(q, "inner"))?;
            let quote_sym = SExpr {
                kind: SExprKind::Symbol("QUOTE".into()),
                range: range.start..(range.start + 1).min(range.end),
            };
            let nil = SExpr {
                kind: SExprKind::Nil,
                range: range.end..range.end,
            };
            let tail = SExpr {
                kind: SExprKind::Cons(Box::new(inner), Box::new(nil)),
                range: range.clone(),
            };
            Ok(SExpr {
                kind: SExprKind::Cons(Box::new(quote_sym), Box::new(tail)),
                range,
            })
        }
        Some("list") => {
            let lst = req_rule(node, "list-expr");
            match lst.element().alternative_name {
                Some("nil") => Ok(SExpr {
                    kind: SExprKind::Nil,
                    range,
                }),
                Some("cons") => {
                    let list = generated::cons::Bindings::cast(lst).expect("matched #cons");
                    let elems = std::iter::once(list.first())
                        .chain(list.rest())
                        .map(lower_sexpr)
                        .collect::<Result<Vec<_>, _>>()?;
                    let mut acc = if let Some(tail) = list.tail() {
                        let dotted =
                            generated::dotted::Bindings::cast(tail).expect("matched dotted-tail");
                        lower_sexpr(dotted.cdr())?
                    } else {
                        SExpr {
                            kind: SExprKind::Nil,
                            range: range.end..range.end,
                        }
                    };
                    for elem in elems.into_iter().rev() {
                        let span = elem.range.start..acc.range.end;
                        acc = SExpr {
                            kind: SExprKind::Cons(Box::new(elem), Box::new(acc)),
                            range: span,
                        };
                    }
                    acc.range = range;
                    Ok(acc)
                }
                _ => unreachable!("grammar guarantees valid alternative"),
            }
        }
        Some("int") => {
            let il = req_rule(node, "int-lit");
            let val: i64 = il
                .text()
                .parse()
                .map_err(|_| err_at(il.span(), format!("integer '{}' out of range", il.text())))?;
            Ok(SExpr {
                kind: SExprKind::Int(val),
                range,
            })
        }
        Some("symbol") => {
            let sym = req_rule(node, "symbol");
            let upper = sym.text().to_ascii_uppercase();
            if upper == "NIL" {
                Ok(SExpr {
                    kind: SExprKind::Nil,
                    range,
                })
            } else {
                Ok(SExpr {
                    kind: SExprKind::Symbol(upper),
                    range,
                })
            }
        }
        _ => unreachable!("grammar guarantees valid alternative"),
    }
}

#[test]
fn dotted_list_preserves_element_and_tail_ranges() {
    let source = "(a λ . z)";
    let values = parse_program(source).unwrap();
    let SExprKind::Cons(a, rest) = &values[0].kind else {
        panic!("expected list")
    };
    let SExprKind::Cons(second, tail) = &rest.kind else {
        panic!("expected second pair")
    };
    assert_eq!(values[0].range, 0..source.len());
    assert_eq!(&source[a.range.clone()], "a");
    assert_eq!(&source[second.range.clone()], "λ");
    assert_eq!(&source[tail.range.clone()], "z");
}

#[test]
fn generated_program_matches_the_interpreted_tree() {
    let source = include_str!("../examples/metacircular.lisp");
    let actual = generated::parse(source, 17).unwrap();
    let expected = compiled_grammar()
        .parser()
        .parse("program", source, 17)
        .unwrap();
    assert_eq!(actual.root(), expected.root());
}
