//! Declarative Forth-2012 Core parser powered by `interloko_grammar`
//! (soon to be extracted as `arbeto`).

use crate::ast::{ForthProgram, Node, NodeKind, TopItem};
use interloko_grammar::{
    CompiledGrammar, RuleNode, Span, TriviaPolicy, interpret_region_compiled,
    parse_grammar_source_full,
};
use std::fmt;
use std::ops::Range;
use std::sync::OnceLock;

/// The Forth-2012 grammar source, compiled once and cached for the process.
pub const GRAMMAR_SOURCE: &str = include_str!("tiny_forth.grammar");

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

/// Return the compiled `interloko_grammar` Forth grammar.
pub fn compiled_grammar() -> &'static CompiledGrammar<'static> {
    static GRAMMAR: OnceLock<CompiledGrammar<'static>> = OnceLock::new();
    GRAMMAR.get_or_init(|| {
        let parsed = parse_grammar_source_full(GRAMMAR_SOURCE);
        assert!(
            parsed.diagnostics.is_empty(),
            "tiny_forth.grammar has source diagnostics: {:?}",
            parsed.diagnostics
        );
        let compiled = CompiledGrammar::compile_named("tiny_forth", parsed.rules)
            .with_trivia_policy(TriviaPolicy::Rule("forth-trivia"));
        let validation = compiled.validate();
        assert!(
            validation.is_empty(),
            "tiny_forth.grammar failed validation: {validation:?}"
        );
        compiled
    })
}

/// Parse a Forth source string into a `ForthProgram`.
pub fn parse_program(source: &str) -> Result<ForthProgram, ParseError> {
    let grammar = compiled_grammar();
    let parsed = interpret_region_compiled(grammar, "program", source, 0)
        .map_err(from_grammar_error)?;
    let mut items = Vec::new();
    for item in parsed.root.children.iter().filter(|c| c.is_rule("item")) {
        items.push(lower_top_item(item)?);
    }
    Ok(ForthProgram { items })
}

fn from_grammar_error(err: interloko_grammar::ParseError<'_>) -> ParseError {
    let expected = if err.expected.is_empty() {
        "valid Forth syntax".to_string()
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

/// Normalize Forth word names to uppercase (Forth-2012 Core words are case-insensitive;
/// e.g. `DUP` and `dup` refer to the same word).
pub(crate) fn normalize_word(name: &str) -> String {
    name.to_ascii_uppercase()
}

fn lower_top_item(node: &RuleNode<'_, '_>) -> Result<TopItem, ParseError> {
    match node.alternative_name {
        Some("colon_def") => {
            let def = child_by_rule(node, "colon-def")
                .ok_or_else(|| err_at(node.span, "missing colon definition"))?;
            let name_node = child_by_binding(def, "name")
                .ok_or_else(|| err_at(def.span, "missing word name after ':'"))?;
            let body = children_by_binding(def, "body")
                .into_iter()
                .map(lower_body_item)
                .collect::<Result<Vec<_>, _>>()?;
            Ok(TopItem::ColonDef {
                name: normalize_word(name_node.text),
                body,
                range: def.span.start..def.span.end,
            })
        }
        Some("variable") => {
            let decl = child_by_rule(node, "variable-decl")
                .ok_or_else(|| err_at(node.span, "missing VARIABLE declaration"))?;
            let name_node = child_by_binding(decl, "name")
                .ok_or_else(|| err_at(decl.span, "missing name after VARIABLE"))?;
            Ok(TopItem::Variable {
                name: normalize_word(name_node.text),
                range: decl.span.start..decl.span.end,
            })
        }
        Some("constant") => {
            let decl = child_by_rule(node, "constant-decl")
                .ok_or_else(|| err_at(node.span, "missing CONSTANT declaration"))?;
            let name_node = child_by_binding(decl, "name")
                .ok_or_else(|| err_at(decl.span, "missing name after CONSTANT"))?;
            Ok(TopItem::Constant {
                name: normalize_word(name_node.text),
                range: decl.span.start..decl.span.end,
            })
        }
        Some("body") => {
            let b = child_by_rule(node, "body-item")
                .ok_or_else(|| err_at(node.span, "missing body item"))?;
            Ok(TopItem::Exec(lower_body_item(b)?))
        }
        _ => Err(err_at(node.span, "invalid top-level Forth item")),
    }
}

fn lower_body_item(node: &RuleNode<'_, '_>) -> Result<Node, ParseError> {
    let range = node.span.start..node.span.end;
    let kind = match node.alternative_name {
        Some("if") => {
            let blk = child_by_rule(node, "if-block")
                .ok_or_else(|| err_at(node.span, "missing IF block"))?;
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
            let blk = child_by_rule(node, "begin-block")
                .ok_or_else(|| err_at(node.span, "missing BEGIN block"))?;
            let head = children_by_binding(blk, "head")
                .into_iter()
                .map(lower_body_item)
                .collect::<Result<Vec<_>, _>>()?;
            let tail = child_by_binding(blk, "tail")
                .ok_or_else(|| err_at(blk.span, "missing UNTIL / AGAIN / WHILE..REPEAT"))?;
            match tail.alternative_name {
                Some("until") => NodeKind::BeginUntil { body: head },
                Some("again") => NodeKind::BeginAgain { body: head },
                Some("while_repeat") => {
                    let body = children_by_binding(tail, "body")
                        .into_iter()
                        .map(lower_body_item)
                        .collect::<Result<Vec<_>, _>>()?;
                    NodeKind::BeginWhileRepeat { cond: head, body }
                }
                _ => return Err(err_at(tail.span, "invalid BEGIN loop terminator")),
            }
        }
        Some("do") => {
            let blk = child_by_rule(node, "do-block")
                .ok_or_else(|| err_at(node.span, "missing DO block"))?;
            let body = children_by_binding(blk, "body")
                .into_iter()
                .map(lower_body_item)
                .collect::<Result<Vec<_>, _>>()?;
            let end_kw = child_by_binding(blk, "end_kw")
                .ok_or_else(|| err_at(blk.span, "missing LOOP or +LOOP"))?;
            let plus = end_kw.alternative_name == Some("plus_loop");
            NodeKind::DoLoop { body, plus }
        }
        Some("dot_quote") => {
            let dq = child_by_rule(node, "dot-quote")
                .ok_or_else(|| err_at(node.span, "missing .\" string"))?;
            // Strip opening `." ` (3 bytes) and closing `"` (1 byte)
            let raw = dq.text;
            let text = &raw[3..raw.len() - 1];
            NodeKind::DotQuote(text.to_string())
        }
        Some("s_quote") => {
            let sq = child_by_rule(node, "s-quote")
                .ok_or_else(|| err_at(node.span, "missing S\" string"))?;
            // Strip opening `S" ` (3 bytes) and closing `"` (1 byte)
            let raw = sq.text;
            let text = &raw[3..raw.len() - 1];
            NodeKind::SQuote(text.to_string())
        }
        Some("char_lit") => {
            let cl = child_by_rule(node, "char-lit")
                .ok_or_else(|| err_at(node.span, "missing CHAR literal"))?;
            let ch_node = child_by_binding(cl, "ch")
                .ok_or_else(|| err_at(cl.span, "missing character after CHAR"))?;
            let ch = ch_node
                .text
                .chars()
                .next()
                .ok_or_else(|| err_at(ch_node.span, "empty CHAR literal"))?;
            NodeKind::Number(i64::from(ch as u32))
        }
        Some("number") => {
            let nl = child_by_rule(node, "number-lit")
                .ok_or_else(|| err_at(node.span, "missing number literal"))?;
            let raw = nl.text;
            let val = if let Some(hex) = raw.strip_prefix('$') {
                i64::from_str_radix(hex, 16)
            } else {
                raw.parse::<i64>()
            }
            .map_err(|_| err_at(nl.span, format!("integer literal '{raw}' out of range")))?;
            NodeKind::Number(val)
        }
        Some("word") => {
            let wc = child_by_rule(node, "word-call")
                .ok_or_else(|| err_at(node.span, "missing word"))?;
            NodeKind::Word(normalize_word(wc.text))
        }
        _ => return Err(err_at(node.span, "invalid Forth token")),
    };
    Ok(Node { kind, range })
}
