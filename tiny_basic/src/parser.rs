//! Declarative grammar-driven parser for Dennis Allison's Tiny BASIC and
//! Li-Chen Wang's Palo Alto Tiny BASIC, powered by `arbeto`.

use crate::ast::{
    BasicProgram, BinOp, Expr, ExprKind, InputItem, LValue, Line, PrintElem, RelOp, Stmt,
};
use arbeto::{Grammar, Span, SyntaxNode};
use std::collections::BTreeMap;
use std::fmt;
use std::ops::Range;
use std::sync::OnceLock;

/// The Tiny BASIC grammar source, compiled once and cached for the process.
pub const GRAMMAR_SOURCE: &str = include_str!("tiny_basic.arbeto");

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

/// Return the compiled `arbeto` Tiny BASIC grammar (ready to inspect
/// or extend with dialect layers).
pub fn compiled_grammar() -> &'static Grammar<'static> {
    static GRAMMAR: OnceLock<Grammar<'static>> = OnceLock::new();
    GRAMMAR.get_or_init(|| {
        Grammar::compile(GRAMMAR_SOURCE)
            .expect("grammar source should compile and validate cleanly")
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
            let parsed = grammar
                .parser()
                .parse("line", line_slice, line_start)
                .map_err(from_grammar_error)?;
            let number_node =
                child_by_binding(parsed.matched().expect("matched root node"), "number")
                    .ok_or_else(|| {
                        err_at(
                            parsed.matched().expect("matched root node").span(),
                            "expected line number",
                        )
                    })?;
            let number = parse_line_number_node(number_node)?;

            if let Some(body_node) =
                child_by_binding(parsed.matched().expect("matched root node"), "body")
            {
                let stmts = lower_stmt_list(body_node)?;
                by_num.insert(
                    number,
                    Line {
                        number,
                        stmts,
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

/// Parse one or more unnumbered immediate statements (for the REPL).
pub fn parse_statements(source: &str) -> Result<Vec<Stmt>, ParseError> {
    let grammar = compiled_grammar();
    let parsed = grammar
        .parser()
        .parse("stmt-list", source, 0)
        .map_err(from_grammar_error)?;
    lower_stmt_list(parsed.matched().expect("matched root node"))
}

/// Parse a single unnumbered immediate statement (for the REPL).
pub fn parse_statement(source: &str) -> Result<Stmt, ParseError> {
    let grammar = compiled_grammar();
    let parsed = grammar
        .parser()
        .parse("statement", source, 0)
        .map_err(from_grammar_error)?;
    lower_statement(parsed.matched().expect("matched root node"))
}

fn from_grammar_error(err: arbeto::ParseError<'_>) -> ParseError {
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

fn child_by_binding<'t, 'g, 's>(
    node: SyntaxNode<'t, 'g, 's>,
    binding: &str,
) -> Option<SyntaxNode<'t, 'g, 's>> {
    node.child_by_binding(binding)
}

fn child_by_rule<'t, 'g, 's>(
    node: SyntaxNode<'t, 'g, 's>,
    rule: &str,
) -> Option<SyntaxNode<'t, 'g, 's>> {
    node.children().find(|child| child.is_rule(rule))
}

fn parse_line_number_node(node: SyntaxNode<'_, '_, '_>) -> Result<u16, ParseError> {
    let n: u16 = node.text().parse().map_err(|_| {
        err_at(
            node.span(),
            format!("line number '{}' out of range (1..=32767)", node.text()),
        )
    })?;
    if n == 0 || n > 32767 {
        return Err(err_at(
            node.span(),
            format!("line number {n} out of range (1..=32767)"),
        ));
    }
    Ok(n)
}

fn parse_var_node(node: SyntaxNode<'_, '_, '_>) -> Result<u8, ParseError> {
    let b = node
        .text()
        .as_bytes()
        .first()
        .copied()
        .ok_or_else(|| err_at(node.span(), "expected variable (A-Z)"))?;
    if node.text().len() != 1 || !b.is_ascii_alphabetic() {
        return Err(err_at(
            node.span(),
            "Tiny BASIC variables must be a single letter A-Z",
        ));
    }
    Ok(b.to_ascii_uppercase() - b'A')
}

fn parse_string_node(node: SyntaxNode<'_, '_, '_>) -> Result<String, ParseError> {
    if node.text().len() < 2 {
        return Err(err_at(node.span(), "invalid string literal"));
    }
    Ok(node.text()[1..node.text().len() - 1].to_string())
}

fn lower_lvalue(node: SyntaxNode<'_, '_, '_>) -> Result<LValue, ParseError> {
    match node.element().alternative_name {
        Some("var") => {
            let v = child_by_rule(node, "var")
                .ok_or_else(|| err_at(node.span(), "missing variable in lvalue"))?;
            Ok(LValue::Var(parse_var_node(v)?))
        }
        Some("array") => {
            let arr = child_by_rule(node, "array-access")
                .ok_or_else(|| err_at(node.span(), "missing array-access"))?;
            let idx = lower_expr(
                child_by_binding(arr, "index")
                    .ok_or_else(|| err_at(arr.span(), "missing array index"))?,
            )?;
            Ok(LValue::Array(idx))
        }
        _ => Err(err_at(node.span(), "expected variable or @(expr)")),
    }
}

fn lower_stmt_list(node: SyntaxNode<'_, '_, '_>) -> Result<Vec<Stmt>, ParseError> {
    let mut stmts = Vec::new();
    let first =
        child_by_binding(node, "first").ok_or_else(|| err_at(node.span(), "missing statement"))?;
    stmts.push(lower_statement(first)?);
    for tail in node.children().filter(|c| c.is_rule("stmt-tail")) {
        let s = child_by_binding(tail, "stmt")
            .ok_or_else(|| err_at(tail.span(), "missing statement after separator"))?;
        stmts.push(lower_statement(s)?);
    }
    Ok(stmts)
}

fn lower_print_item(item: SyntaxNode<'_, '_, '_>) -> Result<PrintElem, ParseError> {
    match item.element().alternative_name {
        Some("width") => {
            let w_node = child_by_rule(item, "width-item")
                .ok_or_else(|| err_at(item.span(), "missing width specifier"))?;
            let expr = lower_expr(
                child_by_binding(w_node, "width")
                    .ok_or_else(|| err_at(w_node.span(), "missing width expression"))?,
            )?;
            Ok(PrintElem::Width(expr))
        }
        Some("string") => {
            let s_node = child_by_rule(item, "string-literal")
                .ok_or_else(|| err_at(item.span(), "missing string literal"))?;
            Ok(PrintElem::Str(parse_string_node(s_node)?))
        }
        Some("expr") => {
            let e_node = child_by_rule(item, "expr")
                .ok_or_else(|| err_at(item.span(), "missing expression in PRINT"))?;
            Ok(PrintElem::Expr(lower_expr(e_node)?))
        }
        _ => Err(err_at(item.span(), "invalid PRINT item")),
    }
}

fn lower_statement(node: SyntaxNode<'_, '_, '_>) -> Result<Stmt, ParseError> {
    match node.element().alternative_name {
        Some("rem") => {
            let rem_stmt = child_by_rule(node, "rem-stmt")
                .ok_or_else(|| err_at(node.span(), "missing REM body"))?;
            let text = child_by_rule(rem_stmt, "rem-rest")
                .map(|n| n.text().trim().to_string())
                .unwrap_or_default();
            Ok(Stmt::Rem(text))
        }
        Some("print") => {
            let print_stmt = child_by_rule(node, "print-stmt")
                .ok_or_else(|| err_at(node.span(), "missing PRINT body"))?;
            let mut items = Vec::new();
            let mut newline = true;
            if let Some(body) = child_by_rule(print_stmt, "print-body") {
                let first = child_by_binding(body, "first")
                    .ok_or_else(|| err_at(body.span(), "missing first PRINT item"))?;
                let mut width_active = first.element().alternative_name == Some("width");
                let mut prev_kind = first.element().alternative_name;
                items.push(lower_print_item(first)?);

                for tail in body.children().filter(|c| c.is_rule("print-tail")) {
                    let sep = child_by_binding(tail, "sep")
                        .ok_or_else(|| err_at(tail.span(), "missing PRINT separator"))?;
                    let next_item = child_by_binding(tail, "item")
                        .ok_or_else(|| err_at(tail.span(), "missing PRINT item after separator"))?;
                    let next_kind = next_item.element().alternative_name;
                    // In PATB, strings print verbatim with `,`; emit a single space between
                    // unformatted comma-separated numeric values (e.g. `PRINT 1, 2` or
                    // `PRINT 'ok', A`), while `#n` width specs control exact alignment.
                    if sep.element().alternative_name == Some("comma")
                        && prev_kind != Some("width")
                        && next_kind != Some("width")
                        && !width_active
                        && (prev_kind == Some("expr") || next_kind == Some("expr"))
                    {
                        items.push(PrintElem::Tab);
                    }
                    if next_kind == Some("width") {
                        width_active = true;
                    }
                    prev_kind = next_kind;
                    items.push(lower_print_item(next_item)?);
                }

                if let Some(trailing) = child_by_binding(body, "trailing") {
                    if trailing.element().alternative_name == Some("comma")
                        && prev_kind == Some("expr")
                    {
                        items.push(PrintElem::Tab);
                    }
                    newline = false;
                }
            }
            Ok(Stmt::Print { items, newline })
        }
        Some("if") => {
            let if_stmt = child_by_rule(node, "if-stmt")
                .ok_or_else(|| err_at(node.span(), "missing IF body"))?;
            let cond = lower_expr(
                child_by_binding(if_stmt, "cond")
                    .ok_or_else(|| err_at(if_stmt.span(), "missing IF condition"))?,
            )?;
            let then_body = child_by_binding(if_stmt, "then_body")
                .ok_or_else(|| err_at(if_stmt.span(), "missing THEN statement"))?;
            let then_stmts = lower_stmt_list(then_body)?;
            Ok(Stmt::If { cond, then_stmts })
        }
        Some("for") => {
            let for_stmt = child_by_rule(node, "for-stmt")
                .ok_or_else(|| err_at(node.span(), "missing FOR body"))?;
            let var = parse_var_node(
                child_by_rule(for_stmt, "var")
                    .ok_or_else(|| err_at(for_stmt.span(), "missing loop variable in FOR"))?,
            )?;
            let start = lower_expr(
                child_by_binding(for_stmt, "start")
                    .ok_or_else(|| err_at(for_stmt.span(), "missing FOR start expr"))?,
            )?;
            let limit = lower_expr(
                child_by_binding(for_stmt, "limit")
                    .ok_or_else(|| err_at(for_stmt.span(), "missing FOR TO limit expr"))?,
            )?;
            let step = if let Some(step_node) = child_by_binding(for_stmt, "step") {
                Some(lower_expr(
                    child_by_binding(step_node, "value")
                        .ok_or_else(|| err_at(step_node.span(), "missing FOR STEP expr"))?,
                )?)
            } else {
                None
            };
            Ok(Stmt::For {
                var,
                start,
                limit,
                step,
            })
        }
        Some("next") => {
            let next_stmt = child_by_rule(node, "next-stmt")
                .ok_or_else(|| err_at(node.span(), "missing NEXT body"))?;
            let var = parse_var_node(
                child_by_rule(next_stmt, "var")
                    .ok_or_else(|| err_at(next_stmt.span(), "missing loop variable in NEXT"))?,
            )?;
            Ok(Stmt::Next(var))
        }
        Some("goto") => {
            let goto_stmt = child_by_rule(node, "goto-stmt")
                .ok_or_else(|| err_at(node.span(), "missing GOTO body"))?;
            let target = lower_expr(
                child_by_binding(goto_stmt, "target")
                    .ok_or_else(|| err_at(goto_stmt.span(), "missing GOTO target"))?,
            )?;
            Ok(Stmt::Goto(target))
        }
        Some("gosub") => {
            let gosub_stmt = child_by_rule(node, "gosub-stmt")
                .ok_or_else(|| err_at(node.span(), "missing GOSUB body"))?;
            let target = lower_expr(
                child_by_binding(gosub_stmt, "target")
                    .ok_or_else(|| err_at(gosub_stmt.span(), "missing GOSUB target"))?,
            )?;
            Ok(Stmt::Gosub(target))
        }
        Some("return") => Ok(Stmt::Return),
        Some("input") => {
            let input_stmt = child_by_rule(node, "input-stmt")
                .ok_or_else(|| err_at(node.span(), "missing INPUT body"))?;
            let mut items = Vec::new();
            let first = child_by_binding(input_stmt, "first")
                .ok_or_else(|| err_at(input_stmt.span(), "missing INPUT item"))?;
            items.push(lower_input_item(first)?);
            for tail in input_stmt.children().filter(|c| c.is_rule("input-tail")) {
                let it = child_by_binding(tail, "item")
                    .ok_or_else(|| err_at(tail.span(), "missing INPUT item"))?;
                items.push(lower_input_item(it)?);
            }
            Ok(Stmt::Input(items))
        }
        Some("let") => {
            let let_stmt = child_by_rule(node, "let-stmt")
                .ok_or_else(|| err_at(node.span(), "missing LET body"))?;
            Ok(Stmt::Let(lower_assigns(let_stmt)?))
        }
        Some("implicit_let") => {
            let let_stmt = child_by_rule(node, "implicit-let-stmt")
                .ok_or_else(|| err_at(node.span(), "missing assignment body"))?;
            Ok(Stmt::Let(lower_assigns(let_stmt)?))
        }
        Some("end") => Ok(Stmt::End),
        Some("stop") => Ok(Stmt::Stop),
        _ => Err(err_at(
            node.span(),
            "expected Tiny BASIC statement (PRINT, IF, FOR, NEXT, GOTO, GOSUB, RETURN, INPUT, LET, END, STOP, REM)",
        )),
    }
}

fn lower_input_item(node: SyntaxNode<'_, '_, '_>) -> Result<InputItem, ParseError> {
    match node.element().alternative_name {
        Some("prompt") => {
            let s = child_by_rule(node, "string-literal")
                .ok_or_else(|| err_at(node.span(), "missing prompt string in INPUT"))?;
            Ok(InputItem::Prompt(parse_string_node(s)?))
        }
        Some("target") => {
            let lv = child_by_rule(node, "lvalue")
                .ok_or_else(|| err_at(node.span(), "missing target in INPUT"))?;
            Ok(InputItem::Target(lower_lvalue(lv)?))
        }
        _ => Err(err_at(node.span(), "invalid INPUT item")),
    }
}

fn lower_assign(node: SyntaxNode<'_, '_, '_>) -> Result<(LValue, Expr), ParseError> {
    let target = lower_lvalue(
        child_by_binding(node, "target")
            .ok_or_else(|| err_at(node.span(), "missing target in assignment"))?,
    )?;
    let expr = lower_expr(
        child_by_binding(node, "value")
            .ok_or_else(|| err_at(node.span(), "missing value in assignment"))?,
    )?;
    Ok((target, expr))
}

fn lower_assigns(node: SyntaxNode<'_, '_, '_>) -> Result<Vec<(LValue, Expr)>, ParseError> {
    let mut out = Vec::new();
    let first = child_by_binding(node, "first")
        .ok_or_else(|| err_at(node.span(), "missing first assignment"))?;
    out.push(lower_assign(first)?);
    for tail in node.children().filter(|c| c.is_rule("assign-tail")) {
        let a = child_by_binding(tail, "assign")
            .ok_or_else(|| err_at(tail.span(), "missing assignment after ','"))?;
        out.push(lower_assign(a)?);
    }
    Ok(out)
}

fn lower_expr(node: SyntaxNode<'_, '_, '_>) -> Result<Expr, ParseError> {
    match node.element().alternative_name {
        Some("rel") => {
            let lhs = lower_arith(
                child_by_binding(node, "lhs")
                    .ok_or_else(|| err_at(node.span(), "missing lhs in relational expr"))?,
            )?;
            let op_node = child_by_binding(node, "op")
                .ok_or_else(|| err_at(node.span(), "missing relational operator"))?;
            let op = match op_node.element().alternative_name {
                Some("eq") => RelOp::Eq,
                Some("ne" | "ne_rev" | "ne_hash") => RelOp::Ne,
                Some("lt") => RelOp::Lt,
                Some("le") => RelOp::Le,
                Some("gt") => RelOp::Gt,
                Some("ge") => RelOp::Ge,
                _ => return Err(err_at(op_node.span(), "unknown relational operator")),
            };
            let rhs = lower_arith(
                child_by_binding(node, "rhs")
                    .ok_or_else(|| err_at(node.span(), "missing rhs in relational expr"))?,
            )?;
            Ok(Expr {
                kind: ExprKind::Rel {
                    op,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
                range: node.span().start..node.span().end,
            })
        }
        Some("arith") => {
            let a = child_by_rule(node, "arith")
                .ok_or_else(|| err_at(node.span(), "missing arith in expr"))?;
            lower_arith(a)
        }
        _ => Err(err_at(node.span(), "invalid expression")),
    }
}

fn lower_arith(node: SyntaxNode<'_, '_, '_>) -> Result<Expr, ParseError> {
    match node.element().alternative_name {
        Some("add") | Some("sub") => {
            let op = if node.element().alternative_name == Some("add") {
                BinOp::Add
            } else {
                BinOp::Sub
            };
            let lhs = lower_arith(
                child_by_binding(node, "lhs")
                    .ok_or_else(|| err_at(node.span(), "missing lhs in binary expr"))?,
            )?;
            let rhs = lower_term(
                child_by_binding(node, "rhs")
                    .ok_or_else(|| err_at(node.span(), "missing rhs in binary expr"))?,
            )?;
            Ok(Expr {
                kind: ExprKind::Binary {
                    op,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
                range: node.span().start..node.span().end,
            })
        }
        Some("unary") => {
            let u = child_by_rule(node, "unary-expr")
                .ok_or_else(|| err_at(node.span(), "missing unary-expr"))?;
            let val_node = child_by_binding(u, "value")
                .ok_or_else(|| err_at(u.span(), "missing unary operand"))?;
            match u.element().alternative_name {
                Some("neg") => {
                    // Preserve Tiny BASIC's literal `-32768` (i16::MIN) handling
                    if let Some(num_node) = unwrap_sole_number(val_node)
                        && num_node.text() == "32768"
                    {
                        return Ok(Expr {
                            kind: ExprKind::Number(i16::MIN),
                            range: node.span().start..node.span().end,
                        });
                    }
                    let inner = lower_term(val_node)?;
                    Ok(Expr {
                        kind: ExprKind::Neg(Box::new(inner)),
                        range: node.span().start..node.span().end,
                    })
                }
                Some("pos") => lower_term(val_node),
                _ => Err(err_at(u.span(), "unknown unary expression")),
            }
        }
        Some("term") => {
            let t = child_by_rule(node, "term")
                .ok_or_else(|| err_at(node.span(), "missing term in expr"))?;
            lower_term(t)
        }
        _ => Err(err_at(node.span(), "invalid arithmetic expression")),
    }
}

/// If a `term` node is a bare single `number` factor (e.g., `-32768`), return it.
fn unwrap_sole_number<'t, 'g, 's>(
    term_node: SyntaxNode<'t, 'g, 's>,
) -> Option<SyntaxNode<'t, 'g, 's>> {
    if term_node.element().alternative_name != Some("factor") {
        return None;
    }
    let factor = child_by_rule(term_node, "factor")?;
    if factor.element().alternative_name != Some("number") {
        return None;
    }
    child_by_rule(factor, "number")
}

fn lower_term(node: SyntaxNode<'_, '_, '_>) -> Result<Expr, ParseError> {
    match node.element().alternative_name {
        Some("mul") | Some("div") => {
            let op = if node.element().alternative_name == Some("mul") {
                BinOp::Mul
            } else {
                BinOp::Div
            };
            let lhs = lower_term(
                child_by_binding(node, "lhs")
                    .ok_or_else(|| err_at(node.span(), "missing lhs in term"))?,
            )?;
            let rhs = lower_factor(
                child_by_binding(node, "rhs")
                    .ok_or_else(|| err_at(node.span(), "missing rhs in term"))?,
            )?;
            Ok(Expr {
                kind: ExprKind::Binary {
                    op,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
                range: node.span().start..node.span().end,
            })
        }
        Some("factor") => {
            let f = child_by_rule(node, "factor")
                .ok_or_else(|| err_at(node.span(), "missing factor in term"))?;
            lower_factor(f)
        }
        _ => Err(err_at(node.span(), "invalid term")),
    }
}

fn lower_factor(node: SyntaxNode<'_, '_, '_>) -> Result<Expr, ParseError> {
    match node.element().alternative_name {
        Some("paren") => {
            let mut inner = lower_expr(
                child_by_binding(node, "inner")
                    .ok_or_else(|| err_at(node.span(), "missing parenthesized expr"))?,
            )?;
            inner.range = node.span().start..node.span().end;
            Ok(inner)
        }
        Some("array") => {
            let arr = child_by_rule(node, "array-access")
                .ok_or_else(|| err_at(node.span(), "missing array-access"))?;
            let idx = lower_expr(
                child_by_binding(arr, "index")
                    .ok_or_else(|| err_at(arr.span(), "missing array index"))?,
            )?;
            Ok(Expr {
                kind: ExprKind::Array(Box::new(idx)),
                range: node.span().start..node.span().end,
            })
        }
        Some("rnd") => {
            let call = child_by_rule(node, "rnd-call")
                .ok_or_else(|| err_at(node.span(), "missing RND call"))?;
            let arg = lower_expr(
                child_by_binding(call, "arg")
                    .ok_or_else(|| err_at(call.span(), "missing RND argument"))?,
            )?;
            Ok(Expr {
                kind: ExprKind::Rnd(Box::new(arg)),
                range: node.span().start..node.span().end,
            })
        }
        Some("abs") => {
            let call = child_by_rule(node, "abs-call")
                .ok_or_else(|| err_at(node.span(), "missing ABS call"))?;
            let arg = lower_expr(
                child_by_binding(call, "arg")
                    .ok_or_else(|| err_at(call.span(), "missing ABS argument"))?,
            )?;
            Ok(Expr {
                kind: ExprKind::Abs(Box::new(arg)),
                range: node.span().start..node.span().end,
            })
        }
        Some("size") => Ok(Expr {
            kind: ExprKind::Size,
            range: node.span().start..node.span().end,
        }),
        Some("number") => {
            let num_node = child_by_rule(node, "number")
                .ok_or_else(|| err_at(node.span(), "missing number literal"))?;
            let val: i32 = num_node.text().parse().map_err(|_| {
                err_at(
                    num_node.span(),
                    format!("integer literal '{}' out of range", num_node.text()),
                )
            })?;
            if val > i32::from(i16::MAX) {
                return Err(err_at(
                    num_node.span(),
                    format!("integer literal {val} exceeds 16-bit signed max (32767)"),
                ));
            }
            Ok(Expr {
                kind: ExprKind::Number(val as i16),
                range: node.span().start..node.span().end,
            })
        }
        Some("var") => {
            let v_node = child_by_rule(node, "var")
                .ok_or_else(|| err_at(node.span(), "missing variable"))?;
            let var = parse_var_node(v_node)?;
            Ok(Expr {
                kind: ExprKind::Var(var),
                range: node.span().start..node.span().end,
            })
        }
        _ => Err(err_at(
            node.span(),
            "expected number, variable, @(expr), RND, ABS, SIZE, or '('",
        )),
    }
}
