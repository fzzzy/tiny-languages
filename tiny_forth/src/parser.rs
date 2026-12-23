//! Declarative Forth-2012 Core parser powered by `arbeto`.

use crate::ast::{ForthProgram, Node, NodeKind, TopItem};
use arbeto::{Grammar, SyntaxNode};
use std::fmt;
use std::ops::Range;
use std::sync::OnceLock;

/// The Forth-2012 grammar source, compiled once and cached for the process.
pub const GRAMMAR_SOURCE: &str = include_str!("tiny_forth.arbeto");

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

/// Return the compiled `arbeto` Forth grammar.
pub fn compiled_grammar() -> &'static Grammar<'static> {
    static GRAMMAR: OnceLock<Grammar<'static>> = OnceLock::new();
    GRAMMAR.get_or_init(|| {
        Grammar::compile(GRAMMAR_SOURCE)
            .expect("grammar source should compile and validate cleanly")
    })
}

/// Parse a Forth source string into a `ForthProgram`.
pub fn parse_program(source: &str) -> Result<ForthProgram, ParseError> {
    let grammar = compiled_grammar();
    let parsed = grammar
        .parser()
        .parse("program", source, 0)
        .map_err(from_grammar_error)?;
    let mut items = Vec::new();
    for item in parsed
        .matched()
        .expect("matched root node")
        .children()
        .filter(|c| c.is_rule("item"))
    {
        items.push(lower_top_item(item)?);
    }
    Ok(ForthProgram { items })
}

fn from_grammar_error(err: arbeto::ParseError<'_>) -> ParseError {
    let parts: Vec<String> = err.expected.iter().map(ToString::to_string).collect();
    let expected = format!("expected {}", parts.join(", "));
    ParseError {
        message: expected,
        range: err.span.start..err.span.end,
    }
}

fn child_by_binding<'t, 'g, 's>(
    node: SyntaxNode<'t, 'g, 's>,
    binding: &str,
) -> Option<SyntaxNode<'t, 'g, 's>> {
    node.child_by_binding(binding)
}

fn children_by_binding<'t, 'g, 's>(
    node: SyntaxNode<'t, 'g, 's>,
    binding: &str,
) -> Vec<SyntaxNode<'t, 'g, 's>> {
    node.children()
        .filter(|child| child.element().binding_name == Some(binding))
        .collect()
}

fn child_by_rule<'t, 'g, 's>(
    node: SyntaxNode<'t, 'g, 's>,
    rule: &str,
) -> Option<SyntaxNode<'t, 'g, 's>> {
    node.children().find(|child| child.is_rule(rule))
}

fn req_binding<'t, 'g, 's>(node: SyntaxNode<'t, 'g, 's>, binding: &str) -> SyntaxNode<'t, 'g, 's> {
    child_by_binding(node, binding).expect("grammar guarantees required binding")
}

fn req_rule<'t, 'g, 's>(node: SyntaxNode<'t, 'g, 's>, rule: &str) -> SyntaxNode<'t, 'g, 's> {
    child_by_rule(node, rule).expect("grammar guarantees required rule")
}

/// Normalize Forth word names to uppercase (Forth-2012 Core words are case-insensitive;
/// e.g. `DUP` and `dup` refer to the same word).
pub(crate) fn normalize_word(name: &str) -> String {
    name.to_ascii_uppercase()
}

fn lower_top_item(node: SyntaxNode<'_, '_, '_>) -> Result<TopItem, ParseError> {
    match node.element().alternative_name {
        Some("colon_def") => {
            let def = req_rule(node, "colon-def");
            let name_node = req_binding(def, "name");
            let body = children_by_binding(def, "body")
                .into_iter()
                .map(lower_body_item)
                .collect::<Result<Vec<_>, _>>()?;
            let immediate = child_by_binding(def, "imm").is_some();
            Ok(TopItem::ColonDef {
                name: normalize_word(name_node.text()),
                body,
                immediate,
                range: def.span().start..def.span().end,
            })
        }
        Some("variable") => {
            let decl = req_rule(node, "variable-decl");
            let name_node = req_binding(decl, "name");
            Ok(TopItem::Variable {
                name: normalize_word(name_node.text()),
                range: decl.span().start..decl.span().end,
            })
        }
        Some("constant") => {
            let decl = req_rule(node, "constant-decl");
            let name_node = req_binding(decl, "name");
            Ok(TopItem::Constant {
                name: normalize_word(name_node.text()),
                range: decl.span().start..decl.span().end,
            })
        }
        Some("create") => {
            let decl = req_rule(node, "create-decl");
            let name_node = req_binding(decl, "name");
            Ok(TopItem::Create {
                name: normalize_word(name_node.text()),
                range: decl.span().start..decl.span().end,
            })
        }
        Some("body") => {
            let b = req_rule(node, "body-item");
            Ok(TopItem::Exec(lower_body_item(b)?))
        }
        _ => unreachable!("grammar guarantees valid alternative"),
    }
}

fn lower_body_item(node: SyntaxNode<'_, '_, '_>) -> Result<Node, ParseError> {
    let range = node.span().start..node.span().end;
    let kind = match node.element().alternative_name {
        Some("if") => {
            let blk = req_rule(node, "if-block");
            let then_body = children_by_binding(blk, "then_body")
                .into_iter()
                .map(lower_body_item)
                .collect::<Result<Vec<_>, _>>()?;
            let else_body = if let Some(el) = child_by_binding(blk, "else_part") {
                children_by_binding(el, "body")
                    .into_iter()
                    .map(lower_body_item)
                    .collect::<Result<Vec<_>, _>>()?
            } else {
                Vec::new()
            };
            NodeKind::If {
                then_body,
                else_body,
            }
        }
        Some("begin") => {
            let blk = req_rule(node, "begin-block");
            let head = children_by_binding(blk, "head")
                .into_iter()
                .map(lower_body_item)
                .collect::<Result<Vec<_>, _>>()?;
            let tail = req_binding(blk, "tail");
            match tail.element().alternative_name {
                Some("until") => NodeKind::BeginUntil { body: head },
                Some("again") => NodeKind::BeginAgain { body: head },
                Some("multi_while") => {
                    let cond2 = children_by_binding(tail, "cond2")
                        .into_iter()
                        .map(lower_body_item)
                        .collect::<Result<Vec<_>, _>>()?;
                    let body = children_by_binding(tail, "body")
                        .into_iter()
                        .map(lower_body_item)
                        .collect::<Result<Vec<_>, _>>()?;
                    let after = children_by_binding(tail, "after")
                        .into_iter()
                        .map(lower_body_item)
                        .collect::<Result<Vec<_>, _>>()?;
                    let else_body = if let Some(ep) = child_by_binding(tail, "else_part") {
                        children_by_binding(ep, "body")
                            .into_iter()
                            .map(lower_body_item)
                            .collect::<Result<Vec<_>, _>>()?
                    } else {
                        Vec::new()
                    };
                    NodeKind::BeginMultiWhile {
                        cond1: head,
                        cond2,
                        body,
                        after,
                        else_body,
                    }
                }
                Some("while_repeat") => {
                    let body = children_by_binding(tail, "body")
                        .into_iter()
                        .map(lower_body_item)
                        .collect::<Result<Vec<_>, _>>()?;
                    NodeKind::BeginWhileRepeat { cond: head, body }
                }
                _ => unreachable!("grammar guarantees valid alternative"),
            }
        }
        Some("do") => {
            let blk = req_rule(node, "do-block");
            let body = children_by_binding(blk, "body")
                .into_iter()
                .map(lower_body_item)
                .collect::<Result<Vec<_>, _>>()?;
            let end_kw = req_binding(blk, "end_kw");
            let plus = end_kw.element().alternative_name == Some("plus_loop");
            NodeKind::DoLoop { body, plus }
        }
        Some("dot_quote") => {
            let dq = req_rule(node, "dot-quote");
            // Strip opening `." ` (3 bytes) and closing `"` (1 byte)
            let raw = dq.text();
            let text = &raw[3..raw.len() - 1];
            NodeKind::DotQuote(text.to_string())
        }
        Some("s_quote") => {
            let sq = req_rule(node, "s-quote");
            // Strip opening `S" ` (3 bytes) and closing `"` (1 byte)
            let raw = sq.text();
            let text = &raw[3..raw.len() - 1];
            NodeKind::SQuote(text.to_string())
        }
        Some("tick") => {
            let te = req_rule(node, "tick-expr");
            let target = req_binding(te, "target");
            NodeKind::Tick(target.text().to_ascii_uppercase())
        }
        Some("postpone") => {
            let pe = req_rule(node, "postpone-expr");
            let target = req_binding(pe, "target");
            NodeKind::Postpone(target.text().to_ascii_uppercase())
        }
        Some("bracket_eval") => {
            let be = req_rule(node, "bracket-eval");
            let body = children_by_binding(be, "body")
                .into_iter()
                .map(lower_body_item)
                .collect::<Result<Vec<_>, _>>()?;
            NodeKind::BracketEval(body)
        }
        Some("char_lit") => {
            let cl = req_rule(node, "char-lit");
            let ch_node = req_binding(cl, "ch");
            let ch = ch_node
                .text()
                .chars()
                .next()
                .expect("grammar guarantees non-empty CHAR literal");
            NodeKind::Number(i64::from(ch as u32))
        }

        Some("word") => {
            let wc = req_rule(node, "word-call");
            NodeKind::Word(normalize_word(wc.text()))
        }
        _ => unreachable!("grammar guarantees valid alternative"),
    };
    Ok(Node { kind, range })
}
