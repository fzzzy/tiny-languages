//! Declarative grammar-driven parser for Dennis Allison's Tiny BASIC
//! (PCC Vol. 4 No. 1–3 / DDJ Vol. 1 No. 1, with literal GOTO/GOSUB targets),
//! powered by `interloko_grammar` (soon to be extracted as `alberto`).

use crate::ast::{BasicProgram, BinOp, Expr, ExprKind, Line, PrintItem, RelOp, Stmt};
use interloko_grammar::{
    CompiledGrammar, RuleNode, Span, TriviaPolicy, interpret_region_compiled,
    parse_grammar_source_full,
};
use std::collections::BTreeMap;
use std::fmt;
use std::ops::Range;
use std::sync::OnceLock;

/// The Tiny BASIC grammar source, compiled once and cached for the process.
pub const GRAMMAR_SOURCE: &str = include_str!("tiny_basic.grammar");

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

/// Return the compiled `interloko_grammar` Tiny BASIC grammar (ready to inspect
/// or extend with dialect layers).
pub fn compiled_grammar() -> &'static CompiledGrammar<'static> {
    static GRAMMAR: OnceLock<CompiledGrammar<'static>> = OnceLock::new();
    GRAMMAR.get_or_init(|| {
        let parsed = parse_grammar_source_full(GRAMMAR_SOURCE);
        assert!(
            parsed.diagnostics.is_empty(),
            "tiny_basic.grammar has source diagnostics: {:?}",
            parsed.diagnostics
        );
        let compiled = CompiledGrammar::compile_named("tiny_basic", parsed.rules)
            .with_trivia_policy(TriviaPolicy::Rule("hspace"));
        let validation = compiled.validate();
        assert!(
            validation.is_empty(),
            "tiny_basic.grammar failed validation: {validation:?}"
        );
        compiled
    })
}

/// Parse a whole multi-line Tiny BASIC program (lines sorted by line number;
/// duplicate line numbers overwrite earlier ones, and bare line numbers delete
/// earlier ones, just like classic BASIC).
pub fn parse_program(source: &str) -> Result<BasicProgram, ParseError> {
    let grammar = compiled_grammar();
    let mut by_num: BTreeMap<u16, Line> = BTreeMap::new();
    let mut offset = 0usize;

    for raw_line in source.split_inclusive('\n') {
        let line_len = raw_line.len();
        let trimmed = raw_line.trim_end_matches(['\r', '\n']);
        let leading = trimmed.len() - trimmed.trim_start().len();
        let content = trimmed.trim();
        if !content.is_empty() {
            let line_start = offset + leading;
            let line_slice = &trimmed[leading..];
            let parsed = interpret_region_compiled(grammar, "line", line_slice, line_start)
                .map_err(from_grammar_error)?;
            let number_node = child_by_binding(&parsed.root, "number")
                .ok_or_else(|| err_at(parsed.root.span, "expected line number"))?;
            let number = parse_line_number_node(number_node)?;

            if let Some(stmt_node) = child_by_binding(&parsed.root, "body") {
                let stmt = lower_statement(stmt_node)?;
                by_num.insert(
                    number,
                    Line {
                        number,
                        stmt,
                        range: line_start..(offset + trimmed.len()),
                    },
                );
            } else {
                // Bare line number deletes the line
                by_num.remove(&number);
            }
        }
        offset += line_len;
    }

    Ok(BasicProgram {
        lines: by_num.into_values().collect(),
    })
}

/// Parse a single unnumbered immediate statement (for the REPL).
pub fn parse_statement(source: &str) -> Result<Stmt, ParseError> {
    let grammar = compiled_grammar();
    let parsed = interpret_region_compiled(grammar, "statement", source, 0)
        .map_err(from_grammar_error)?;
    lower_statement(&parsed.root)
}

fn from_grammar_error(err: interloko_grammar::ParseError<'_>) -> ParseError {
    let expected = if err.expected.is_empty() {
        "valid Tiny BASIC syntax".to_string()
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

fn child_by_binding<'a, 'g, 's>(node: &'a RuleNode<'g, 's>, binding: &str) -> Option<&'a RuleNode<'g, 's>> {
    node.children
        .iter()
        .find(|child| child.binding_name == Some(binding))
}

fn child_by_rule<'a, 'g, 's>(node: &'a RuleNode<'g, 's>, rule: &str) -> Option<&'a RuleNode<'g, 's>> {
    node.children.iter().find(|child| child.is_rule(rule))
}

fn parse_line_number_node(node: &RuleNode<'_, '_>) -> Result<u16, ParseError> {
    let n: u16 = node.text.parse().map_err(|_| {
        err_at(
            node.span,
            format!("line number '{}' out of range (1..=32767)", node.text),
        )
    })?;
    if n == 0 || n > 32767 {
        return Err(err_at(
            node.span,
            format!("line number {n} out of range (1..=32767)"),
        ));
    }
    Ok(n)
}

fn parse_var_node(node: &RuleNode<'_, '_>) -> Result<u8, ParseError> {
    let b = node
        .text
        .as_bytes()
        .first()
        .copied()
        .ok_or_else(|| err_at(node.span, "expected variable (A-Z)"))?;
    if node.text.len() != 1 || !b.is_ascii_alphabetic() {
        return Err(err_at(
            node.span,
            "Tiny BASIC variables must be a single letter A-Z",
        ));
    }
    Ok(b.to_ascii_uppercase() - b'A')
}

fn lower_statement(node: &RuleNode<'_, '_>) -> Result<Stmt, ParseError> {
    match node.alternative_name {
        Some("rem") => {
            let rem_stmt = child_by_rule(node, "rem-stmt")
                .ok_or_else(|| err_at(node.span, "missing REM body"))?;
            let text = child_by_rule(rem_stmt, "rem-rest")
                .map(|n| n.text.trim().to_string())
                .unwrap_or_default();
            Ok(Stmt::Rem(text))
        }
        Some("print") => {
            let print_stmt = child_by_rule(node, "print-stmt")
                .ok_or_else(|| err_at(node.span, "missing PRINT body"))?;
            let mut items = Vec::new();
            if let Some(list) = child_by_rule(print_stmt, "print-list") {
                for item in list.children.iter().filter(|c| c.is_rule("print-item")) {
                    match item.alternative_name {
                        Some("string") => {
                            let s_node = child_by_rule(item, "string-literal")
                                .ok_or_else(|| err_at(item.span, "missing string literal"))?;
                            let inner = &s_node.text[1..s_node.text.len() - 1];
                            items.push(PrintItem::Str(inner.to_string()));
                        }
                        Some("expr") => {
                            let e_node = child_by_rule(item, "expr")
                                .ok_or_else(|| err_at(item.span, "missing expression in PRINT"))?;
                            items.push(PrintItem::Expr(lower_expr(e_node)?));
                        }
                        _ => return Err(err_at(item.span, "invalid PRINT item")),
                    }
                }
            }
            Ok(Stmt::Print(items))
        }
        Some("if") => {
            let if_stmt = child_by_rule(node, "if-stmt")
                .ok_or_else(|| err_at(node.span, "missing IF body"))?;
            let lhs = lower_expr(
                child_by_binding(if_stmt, "lhs")
                    .ok_or_else(|| err_at(if_stmt.span, "missing IF lhs"))?,
            )?;
            let op_node = child_by_binding(if_stmt, "op")
                .ok_or_else(|| err_at(if_stmt.span, "missing IF relational operator"))?;
            let op = match op_node.alternative_name {
                Some("eq") => RelOp::Eq,
                Some("ne" | "ne_rev") => RelOp::Ne,
                Some("lt") => RelOp::Lt,
                Some("le") => RelOp::Le,
                Some("gt") => RelOp::Gt,
                Some("ge") => RelOp::Ge,
                _ => return Err(err_at(op_node.span, "unknown relational operator")),
            };
            let rhs = lower_expr(
                child_by_binding(if_stmt, "rhs")
                    .ok_or_else(|| err_at(if_stmt.span, "missing IF rhs"))?,
            )?;
            let then_stmt = lower_statement(
                child_by_binding(if_stmt, "then_stmt")
                    .ok_or_else(|| err_at(if_stmt.span, "missing THEN statement"))?,
            )?;
            Ok(Stmt::If {
                lhs,
                op,
                rhs,
                then_stmt: Box::new(then_stmt),
            })
        }
        Some("goto") => {
            let goto_stmt = child_by_rule(node, "goto-stmt")
                .ok_or_else(|| err_at(node.span, "missing GOTO body"))?;
            let target = parse_line_number_node(
                child_by_binding(goto_stmt, "target")
                    .ok_or_else(|| err_at(goto_stmt.span, "missing GOTO target"))?,
            )?;
            Ok(Stmt::Goto(target))
        }
        Some("gosub") => {
            let gosub_stmt = child_by_rule(node, "gosub-stmt")
                .ok_or_else(|| err_at(node.span, "missing GOSUB body"))?;
            let target = parse_line_number_node(
                child_by_binding(gosub_stmt, "target")
                    .ok_or_else(|| err_at(gosub_stmt.span, "missing GOSUB target"))?,
            )?;
            Ok(Stmt::Gosub(target))
        }
        Some("return") => Ok(Stmt::Return),
        Some("input") => {
            let input_stmt = child_by_rule(node, "input-stmt")
                .ok_or_else(|| err_at(node.span, "missing INPUT body"))?;
            let mut vars = Vec::new();
            for v in input_stmt.children.iter().filter(|c| c.is_rule("var")) {
                vars.push(parse_var_node(v)?);
            }
            if vars.is_empty() {
                return Err(err_at(input_stmt.span, "expected variable in INPUT"));
            }
            Ok(Stmt::Input(vars))
        }
        Some("let") => {
            let let_stmt = child_by_rule(node, "let-stmt")
                .ok_or_else(|| err_at(node.span, "missing LET body"))?;
            let var = parse_var_node(
                child_by_rule(let_stmt, "var")
                    .ok_or_else(|| err_at(let_stmt.span, "missing variable in LET"))?,
            )?;
            let expr = lower_expr(
                child_by_binding(let_stmt, "value")
                    .ok_or_else(|| err_at(let_stmt.span, "missing expression in LET"))?,
            )?;
            Ok(Stmt::Let { var, expr })
        }
        Some("implicit_let") => {
            let let_stmt = child_by_rule(node, "implicit-let-stmt")
                .ok_or_else(|| err_at(node.span, "missing assignment body"))?;
            let var = parse_var_node(
                child_by_rule(let_stmt, "var")
                    .ok_or_else(|| err_at(let_stmt.span, "missing variable in assignment"))?,
            )?;
            let expr = lower_expr(
                child_by_binding(let_stmt, "value")
                    .ok_or_else(|| err_at(let_stmt.span, "missing expression in assignment"))?,
            )?;
            Ok(Stmt::Let { var, expr })
        }
        Some("end") => Ok(Stmt::End),
        _ => Err(err_at(
            node.span,
            "expected Tiny BASIC statement (PRINT, IF, GOTO, GOSUB, RETURN, INPUT, LET, END, REM)",
        )),
    }
}

fn lower_expr(node: &RuleNode<'_, '_>) -> Result<Expr, ParseError> {
    match node.alternative_name {
        Some("add") | Some("sub") => {
            let op = if node.alternative_name == Some("add") {
                BinOp::Add
            } else {
                BinOp::Sub
            };
            let lhs = lower_expr(
                child_by_binding(node, "lhs")
                    .ok_or_else(|| err_at(node.span, "missing lhs in binary expr"))?,
            )?;
            let rhs = lower_term(
                child_by_binding(node, "rhs")
                    .ok_or_else(|| err_at(node.span, "missing rhs in binary expr"))?,
            )?;
            Ok(Expr {
                kind: ExprKind::Binary {
                    op,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
                range: node.span.start..node.span.end,
            })
        }
        Some("unary") => {
            let u = child_by_rule(node, "unary-expr")
                .ok_or_else(|| err_at(node.span, "missing unary-expr"))?;
            let val_node = child_by_binding(u, "value")
                .ok_or_else(|| err_at(u.span, "missing unary operand"))?;
            match u.alternative_name {
                Some("neg") => {
                    // Preserve Tiny BASIC's literal `-32768` (i16::MIN) handling!
                    if let Some(num_node) = unwrap_sole_number(val_node)
                        && num_node.text == "32768"
                    {
                        return Ok(Expr {
                            kind: ExprKind::Number(i16::MIN),
                            range: node.span.start..node.span.end,
                        });
                    }
                    let inner = lower_term(val_node)?;
                    Ok(Expr {
                        kind: ExprKind::Neg(Box::new(inner)),
                        range: node.span.start..node.span.end,
                    })
                }
                Some("pos") => lower_term(val_node),
                _ => Err(err_at(u.span, "unknown unary expression")),
            }
        }
        Some("term") => {
            let t = child_by_rule(node, "term")
                .ok_or_else(|| err_at(node.span, "missing term in expr"))?;
            lower_term(t)
        }
        _ => Err(err_at(node.span, "invalid expression")),
    }
}

/// If a `term` node is a bare single `number` factor (e.g., `-32768`), return it.
fn unwrap_sole_number<'a, 'g, 's>(term_node: &'a RuleNode<'g, 's>) -> Option<&'a RuleNode<'g, 's>> {
    if term_node.alternative_name != Some("factor") {
        return None;
    }
    let factor = child_by_rule(term_node, "factor")?;
    if factor.alternative_name != Some("number") {
        return None;
    }
    child_by_rule(factor, "number")
}

fn lower_term(node: &RuleNode<'_, '_>) -> Result<Expr, ParseError> {
    match node.alternative_name {
        Some("mul") | Some("div") => {
            let op = if node.alternative_name == Some("mul") {
                BinOp::Mul
            } else {
                BinOp::Div
            };
            let lhs = lower_term(
                child_by_binding(node, "lhs")
                    .ok_or_else(|| err_at(node.span, "missing lhs in term"))?,
            )?;
            let rhs = lower_factor(
                child_by_binding(node, "rhs")
                    .ok_or_else(|| err_at(node.span, "missing rhs in term"))?,
            )?;
            Ok(Expr {
                kind: ExprKind::Binary {
                    op,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
                range: node.span.start..node.span.end,
            })
        }
        Some("factor") => {
            let f = child_by_rule(node, "factor")
                .ok_or_else(|| err_at(node.span, "missing factor in term"))?;
            lower_factor(f)
        }
        _ => Err(err_at(node.span, "invalid term")),
    }
}

fn lower_factor(node: &RuleNode<'_, '_>) -> Result<Expr, ParseError> {
    match node.alternative_name {
        Some("paren") => {
            let mut inner = lower_expr(
                child_by_binding(node, "inner")
                    .ok_or_else(|| err_at(node.span, "missing parenthesized expr"))?,
            )?;
            inner.range = node.span.start..node.span.end;
            Ok(inner)
        }
        Some("number") => {
            let num_node = child_by_rule(node, "number")
                .ok_or_else(|| err_at(node.span, "missing number literal"))?;
            let val: i32 = num_node.text.parse().map_err(|_| {
                err_at(
                    num_node.span,
                    format!("integer literal '{}' out of range", num_node.text),
                )
            })?;
            if val > i32::from(i16::MAX) {
                return Err(err_at(
                    num_node.span,
                    format!("integer literal {val} exceeds 16-bit signed max (32767)"),
                ));
            }
            Ok(Expr {
                kind: ExprKind::Number(val as i16),
                range: node.span.start..node.span.end,
            })
        }
        Some("var") => {
            let v_node = child_by_rule(node, "var")
                .ok_or_else(|| err_at(node.span, "missing variable"))?;
            let var = parse_var_node(v_node)?;
            Ok(Expr {
                kind: ExprKind::Var(var),
                range: node.span.start..node.span.end,
            })
        }
        _ => Err(err_at(node.span, "expected number, variable, or '('")),
    }
}
