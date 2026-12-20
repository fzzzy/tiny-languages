//! Declarative R7RS-small Scheme parser powered by `interloko_grammar`
//! (soon to be extracted as `arbeto`).

use crate::ast::{Datum, DatumKind};
use interloko_grammar::{
    CompiledGrammar, RuleNode, Span, TriviaPolicy, interpret_region_compiled,
    parse_grammar_source_full,
};
use std::fmt;
use std::ops::Range;
use std::sync::OnceLock;

/// The R7RS-small Scheme grammar source, compiled once and cached.
pub const GRAMMAR_SOURCE: &str = include_str!("tiny_scheme.grammar");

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

/// Return the compiled `interloko_grammar` R7RS-small Scheme grammar.
pub fn compiled_grammar() -> &'static CompiledGrammar<'static> {
    static GRAMMAR: OnceLock<CompiledGrammar<'static>> = OnceLock::new();
    GRAMMAR.get_or_init(|| {
        let parsed = parse_grammar_source_full(GRAMMAR_SOURCE);
        assert!(
            parsed.diagnostics.is_empty(),
            "tiny_scheme.grammar has source diagnostics: {:?}",
            parsed.diagnostics
        );
        let compiled = CompiledGrammar::compile_named("tiny_scheme", parsed.rules)
            .with_trivia_policy(TriviaPolicy::Rule("scheme-trivia"));
        let validation = compiled.validate();
        assert!(
            validation.is_empty(),
            "tiny_scheme.grammar failed validation: {validation:?}"
        );
        compiled
    })
}

/// Parse zero or more top-level Scheme datums.
pub fn parse_program(source: &str) -> Result<Vec<Datum>, ParseError> {
    let grammar = compiled_grammar();
    let parsed = interpret_region_compiled(grammar, "program", source, 0)
        .map_err(from_grammar_error)?;
    parsed
        .root
        .children
        .iter()
        .filter(|c| c.is_rule("datum"))
        .map(lower_datum)
        .collect()
}

fn from_grammar_error(err: interloko_grammar::ParseError<'_>) -> ParseError {
    let expected = if err.expected.is_empty() {
        "valid R7RS Scheme datum".to_string()
    } else {
        let parts: Vec<String> = err.expected.iter().map(ToString::to_string).collect();
        format!("expected {}", parts.join(", "))
    };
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

fn child_by_binding<'a, 'g, 's>(
    node: &'a RuleNode<'g, 's>,
    binding: &str,
) -> Option<&'a RuleNode<'g, 's>> {
    node.children
        .iter()
        .find(|child| child.binding_name == Some(binding))
}

fn children_by_binding<'a, 'g, 's>(
    node: &'a RuleNode<'g, 's>,
    binding: &str,
) -> Vec<&'a RuleNode<'g, 's>> {
    node.children
        .iter()
        .filter(|child| child.binding_name == Some(binding))
        .collect()
}

fn child_by_rule<'a, 'g, 's>(
    node: &'a RuleNode<'g, 's>,
    rule: &str,
) -> Option<&'a RuleNode<'g, 's>> {
    node.children.iter().find(|child| child.is_rule(rule))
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
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some(other) => out.push(other),
                None => break,
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn lower_datum(node: &RuleNode<'_, '_>) -> Result<Datum, ParseError> {
    let range = node.span.start..node.span.end;
    match node.alternative_name {
        Some("quote") => {
            let q = child_by_rule(node, "quote-datum")
                .ok_or_else(|| err_at(node.span, "missing quote-datum"))?;
            let inner = lower_datum(
                child_by_binding(q, "inner")
                    .ok_or_else(|| err_at(q.span, "missing quoted datum"))?,
            )?;
            Ok(wrap_tagged_list("quote", inner, range))
        }
        Some("quasiquote") => {
            let q = child_by_rule(node, "quasiquote-datum")
                .ok_or_else(|| err_at(node.span, "missing quasiquote-datum"))?;
            let inner = lower_datum(
                child_by_binding(q, "inner")
                    .ok_or_else(|| err_at(q.span, "missing quasiquoted datum"))?,
            )?;
            Ok(wrap_tagged_list("quasiquote", inner, range))
        }
        Some("unquote") => {
            let q = child_by_rule(node, "unquote-datum")
                .ok_or_else(|| err_at(node.span, "missing unquote-datum"))?;
            let inner = lower_datum(
                child_by_binding(q, "inner")
                    .ok_or_else(|| err_at(q.span, "missing unquoted datum"))?,
            )?;
            Ok(wrap_tagged_list("unquote", inner, range))
        }
        Some("unquote_splicing") => {
            let q = child_by_rule(node, "unquote-splicing-datum")
                .ok_or_else(|| err_at(node.span, "missing unquote-splicing-datum"))?;
            let inner = lower_datum(
                child_by_binding(q, "inner")
                    .ok_or_else(|| err_at(q.span, "missing unquote-splicing datum"))?,
            )?;
            Ok(wrap_tagged_list("unquote-splicing", inner, range))
        }
        Some("vector") => {
            let v = child_by_rule(node, "vector-datum")
                .ok_or_else(|| err_at(node.span, "missing vector-datum"))?;
            let items = children_by_binding(v, "items")
                .into_iter()
                .map(lower_datum)
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Datum {
                kind: DatumKind::Vector(items),
                range,
            })
        }
        Some("list") => {
            let lst = child_by_rule(node, "list-datum")
                .ok_or_else(|| err_at(node.span, "missing list-datum"))?;
            match lst.alternative_name {
                Some("nil") => Ok(Datum {
                    kind: DatumKind::Nil,
                    range,
                }),
                Some("cons") => {
                    let first = lower_datum(
                        child_by_binding(lst, "first")
                            .ok_or_else(|| err_at(lst.span, "missing list head"))?,
                    )?;
                    let mut elems = vec![first];
                    for r in children_by_binding(lst, "rest") {
                        elems.push(lower_datum(r)?);
                    }
                    let mut acc = if let Some(tail) = child_by_binding(lst, "tail") {
                        lower_datum(
                            child_by_binding(tail, "cdr")
                                .ok_or_else(|| err_at(tail.span, "missing dotted cdr"))?,
                        )?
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
                _ => Err(err_at(lst.span, "invalid list")),
            }
        }
        Some("bool") => {
            let b = child_by_rule(node, "bool-lit")
                .ok_or_else(|| err_at(node.span, "missing bool-lit"))?;
            let val = matches!(b.text, "#t" | "#true");
            Ok(Datum {
                kind: DatumKind::Bool(val),
                range,
            })
        }
        Some("string") => {
            let s = child_by_rule(node, "string-lit")
                .ok_or_else(|| err_at(node.span, "missing string-lit"))?;
            Ok(Datum {
                kind: DatumKind::Str(unescape_scheme_string(s.text)),
                range,
            })
        }
        Some("float") => {
            let f = child_by_rule(node, "float-lit")
                .ok_or_else(|| err_at(node.span, "missing float-lit"))?;
            let val: f64 = f
                .text
                .parse()
                .map_err(|_| err_at(f.span, format!("invalid float '{}'", f.text)))?;
            Ok(Datum {
                kind: DatumKind::Float(val),
                range,
            })
        }
        Some("int") => {
            let i = child_by_rule(node, "int-lit")
                .ok_or_else(|| err_at(node.span, "missing int-lit"))?;
            let val: i64 = i
                .text
                .parse()
                .map_err(|_| err_at(i.span, format!("integer '{}' out of range", i.text)))?;
            Ok(Datum {
                kind: DatumKind::Int(val),
                range,
            })
        }
        Some("symbol") => {
            let sym = child_by_rule(node, "symbol")
                .ok_or_else(|| err_at(node.span, "missing symbol"))?;
            Ok(Datum {
                kind: DatumKind::Symbol(sym.text.to_string()),
                range,
            })
        }
        _ => Err(err_at(node.span, "invalid Scheme datum")),
    }
}
