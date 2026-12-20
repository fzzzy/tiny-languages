//! Declarative LISP 1.5 S-expression parser powered by `interloko_grammar`
//! (soon to be extracted as `arbeto`).

use crate::ast::{SExpr, SExprKind};
use interloko_grammar::{
    CompiledGrammar, RuleNode, Span, TriviaPolicy, interpret_region_compiled,
    parse_grammar_source_full,
};
use std::fmt;
use std::ops::Range;
use std::sync::OnceLock;

/// The LISP 1.5 S-expression grammar source, compiled once and cached.
pub const GRAMMAR_SOURCE: &str = include_str!("tiny_lisp.grammar");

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

/// Return the compiled `interloko_grammar` LISP 1.5 grammar.
pub fn compiled_grammar() -> &'static CompiledGrammar<'static> {
    static GRAMMAR: OnceLock<CompiledGrammar<'static>> = OnceLock::new();
    GRAMMAR.get_or_init(|| {
        let parsed = parse_grammar_source_full(GRAMMAR_SOURCE);
        assert!(
            parsed.diagnostics.is_empty(),
            "tiny_lisp.grammar has source diagnostics: {:?}",
            parsed.diagnostics
        );
        let compiled = CompiledGrammar::compile_named("tiny_lisp", parsed.rules)
            .with_trivia_policy(TriviaPolicy::Rule("lisp-trivia"));
        let validation = compiled.validate();
        assert!(
            validation.is_empty(),
            "tiny_lisp.grammar failed validation: {validation:?}"
        );
        compiled
    })
}

/// Parse zero or more top-level S-expressions.
pub fn parse_program(source: &str) -> Result<Vec<SExpr>, ParseError> {
    let grammar = compiled_grammar();
    let parsed = interpret_region_compiled(grammar, "program", source, 0)
        .map_err(from_grammar_error)?;
    parsed
        .root
        .children
        .iter()
        .filter(|c| c.is_rule("sexpr"))
        .map(lower_sexpr)
        .collect()
}

fn from_grammar_error(err: interloko_grammar::ParseError<'_>) -> ParseError {
    let expected = if err.expected.is_empty() {
        "valid LISP 1.5 S-expression".to_string()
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

fn lower_sexpr(node: &RuleNode<'_, '_>) -> Result<SExpr, ParseError> {
    let range = node.span.start..node.span.end;
    match node.alternative_name {
        Some("quote") => {
            let q = child_by_rule(node, "quote-expr")
                .ok_or_else(|| err_at(node.span, "missing quote-expr"))?;
            let inner = lower_sexpr(
                child_by_binding(q, "inner")
                    .ok_or_else(|| err_at(q.span, "missing quoted expression"))?,
            )?;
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
            let lst = child_by_rule(node, "list-expr")
                .ok_or_else(|| err_at(node.span, "missing list-expr"))?;
            match lst.alternative_name {
                Some("nil") => Ok(SExpr {
                    kind: SExprKind::Nil,
                    range,
                }),
                Some("cons") => {
                    let first = lower_sexpr(
                        child_by_binding(lst, "first")
                            .ok_or_else(|| err_at(lst.span, "missing list head"))?,
                    )?;
                    let mut elems = vec![first];
                    for r in children_by_binding(lst, "rest") {
                        elems.push(lower_sexpr(r)?);
                    }
                    let mut acc = if let Some(tail) = child_by_binding(lst, "tail") {
                        lower_sexpr(
                            child_by_binding(tail, "cdr")
                                .ok_or_else(|| err_at(tail.span, "missing dotted cdr"))?,
                        )?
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
                _ => Err(err_at(lst.span, "invalid list")),
            }
        }
        Some("int") => {
            let il = child_by_rule(node, "int-lit")
                .ok_or_else(|| err_at(node.span, "missing int-lit"))?;
            let val: i64 = il
                .text
                .parse()
                .map_err(|_| err_at(il.span, format!("integer '{}' out of range", il.text)))?;
            Ok(SExpr {
                kind: SExprKind::Int(val),
                range,
            })
        }
        Some("symbol") => {
            let sym = child_by_rule(node, "symbol")
                .ok_or_else(|| err_at(node.span, "missing symbol"))?;
            let upper = sym.text.to_ascii_uppercase();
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
        _ => Err(err_at(node.span, "invalid S-expression")),
    }
}
