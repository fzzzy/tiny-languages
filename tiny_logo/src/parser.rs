//! Declarative Logo parser powered by `arbeto`.

use crate::ast::{
    BinOp, ColorSpec, Expr, ExprKind, LogoProgram, MathOp, PrintArg, ProcDef, RelOp, Stmt, StmtKind,
};
use arbeto::{Grammar, Span, SyntaxNode};
use std::fmt;
use std::ops::Range;
use std::sync::OnceLock;

/// The Logo grammar source, compiled once and cached for the process.
pub const GRAMMAR_SOURCE: &str = include_str!("tiny_logo.arbeto");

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

/// Return the compiled `arbeto` Logo grammar.
pub fn compiled_grammar() -> &'static Grammar<'static> {
    static GRAMMAR: OnceLock<Grammar<'static>> = OnceLock::new();
    GRAMMAR.get_or_init(|| {
        Grammar::compile(GRAMMAR_SOURCE)
            .expect("tiny_logo.arbeto should compile and validate cleanly")
    })
}

/// Parse Logo source into a `LogoProgram`.
pub fn parse_program(source: &str) -> Result<LogoProgram, ParseError> {
    let grammar = compiled_grammar();
    let parsed = grammar
        .parser()
        .parse("program", source, 0)
        .map_err(from_grammar_error)?;
    let root = parsed.matched().expect("matched program root");

    let mut procs = Vec::new();
    let mut stmts = Vec::new();
    for item in root.children().filter(|c| c.is_rule("top-item")) {
        match item.element().alternative_name {
            Some("proc_def") => {
                let def = child_by_rule(item, "proc-def")
                    .ok_or_else(|| err_at(item.span(), "missing proc-def"))?;
                procs.push(lower_proc_def(def)?);
            }
            Some("stmt") => {
                let st = child_by_rule(item, "stmt")
                    .ok_or_else(|| err_at(item.span(), "missing stmt"))?;
                stmts.push(lower_stmt(st)?);
            }
            _ => return Err(err_at(item.span(), "invalid top-level Logo item")),
        }
    }
    Ok(LogoProgram { procs, stmts })
}

fn from_grammar_error(err: arbeto::ParseError<'_>) -> ParseError {
    let expected = if err.expected.is_empty() {
        "valid Logo syntax".to_string()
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

fn children_by_binding<'t, 'g, 's>(
    node: SyntaxNode<'t, 'g, 's>,
    binding: &str,
) -> Vec<SyntaxNode<'t, 'g, 's>> {
    node.children()
        .filter(|c| c.element().binding_name == Some(binding))
        .collect()
}

fn child_by_rule<'t, 'g, 's>(
    node: SyntaxNode<'t, 'g, 's>,
    rule: &str,
) -> Option<SyntaxNode<'t, 'g, 's>> {
    node.children().find(|c| c.is_rule(rule))
}

fn norm(name: &str) -> String {
    name.to_ascii_uppercase()
}

fn lower_proc_def(node: SyntaxNode<'_, '_, '_>) -> Result<ProcDef, ParseError> {
    let name_node =
        child_by_binding(node, "name").ok_or_else(|| err_at(node.span(), "missing TO name"))?;
    let mut params = Vec::new();
    for p in children_by_binding(node, "params") {
        let pn = child_by_binding(p, "name")
            .ok_or_else(|| err_at(p.span(), "missing parameter name"))?;
        params.push(norm(pn.text()));
    }
    let body = children_by_binding(node, "body")
        .into_iter()
        .map(lower_stmt)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(ProcDef {
        name: norm(name_node.text()),
        params,
        body,
        range: node.span().start..node.span().end,
    })
}

fn lower_block(node: SyntaxNode<'_, '_, '_>) -> Result<Vec<Stmt>, ParseError> {
    children_by_binding(node, "body")
        .into_iter()
        .map(lower_stmt)
        .collect()
}

fn lower_stmt(node: SyntaxNode<'_, '_, '_>) -> Result<Stmt, ParseError> {
    let range = node.span().start..node.span().end;
    let kind = match node.element().alternative_name {
        Some("repeat") => {
            let r = child_by_rule(node, "repeat-stmt")
                .ok_or_else(|| err_at(node.span(), "missing repeat-stmt"))?;
            let count = lower_expr(
                child_by_binding(r, "count")
                    .ok_or_else(|| err_at(r.span(), "missing REPEAT count"))?,
            )?;
            let body = lower_block(
                child_by_binding(r, "body")
                    .ok_or_else(|| err_at(r.span(), "missing REPEAT block"))?,
            )?;
            StmtKind::Repeat { count, body }
        }
        Some("ifelse") => {
            let s = child_by_rule(node, "ifelse-stmt")
                .ok_or_else(|| err_at(node.span(), "missing ifelse-stmt"))?;
            let cond = lower_expr(
                child_by_binding(s, "cond")
                    .ok_or_else(|| err_at(s.span(), "missing IFELSE condition"))?,
            )?;
            let then_body = lower_block(
                child_by_binding(s, "then_block")
                    .ok_or_else(|| err_at(s.span(), "missing IFELSE then-block"))?,
            )?;
            let else_body = lower_block(
                child_by_binding(s, "else_block")
                    .ok_or_else(|| err_at(s.span(), "missing IFELSE else-block"))?,
            )?;
            StmtKind::IfElse {
                cond,
                then_body,
                else_body,
            }
        }
        Some("if") => {
            let s = child_by_rule(node, "if-stmt")
                .ok_or_else(|| err_at(node.span(), "missing if-stmt"))?;
            let cond = lower_expr(
                child_by_binding(s, "cond")
                    .ok_or_else(|| err_at(s.span(), "missing IF condition"))?,
            )?;
            let then_body = lower_block(
                child_by_binding(s, "then_block")
                    .ok_or_else(|| err_at(s.span(), "missing IF block"))?,
            )?;
            StmtKind::If { cond, then_body }
        }
        Some("make") => {
            let s = child_by_rule(node, "make-stmt")
                .ok_or_else(|| err_at(node.span(), "missing make-stmt"))?;
            let var = child_by_binding(s, "var")
                .ok_or_else(|| err_at(s.span(), "missing MAKE variable"))?;
            let name = norm(var.text().trim_start_matches('"'));
            let value = lower_expr(
                child_by_binding(s, "value")
                    .ok_or_else(|| err_at(s.span(), "missing MAKE value"))?,
            )?;
            StmtKind::Make { name, value }
        }
        Some("setxy") => {
            let s = child_by_rule(node, "setxy-stmt")
                .ok_or_else(|| err_at(node.span(), "missing setxy-stmt"))?;
            let x = lower_expr(
                child_by_binding(s, "x").ok_or_else(|| err_at(s.span(), "missing SETXY x"))?,
            )?;
            let y = lower_expr(
                child_by_binding(s, "y").ok_or_else(|| err_at(s.span(), "missing SETXY y"))?,
            )?;
            StmtKind::SetXY(x, y)
        }
        Some("arc") => {
            let s = child_by_rule(node, "arc-stmt")
                .ok_or_else(|| err_at(node.span(), "missing arc-stmt"))?;
            let angle = lower_expr(
                child_by_binding(s, "angle")
                    .ok_or_else(|| err_at(s.span(), "missing ARC angle"))?,
            )?;
            let radius = lower_expr(
                child_by_binding(s, "radius")
                    .ok_or_else(|| err_at(s.span(), "missing ARC radius"))?,
            )?;
            StmtKind::Arc { angle, radius }
        }
        Some("setpencolor") => {
            let s = child_by_rule(node, "setpencolor-stmt")
                .ok_or_else(|| err_at(node.span(), "missing setpencolor-stmt"))?;
            let c = child_by_binding(s, "color")
                .ok_or_else(|| err_at(s.span(), "missing SETPENCOLOR color"))?;
            let spec = match c.element().alternative_name {
                Some("rgb") => {
                    let rgb = child_by_rule(c, "rgb-list")
                        .ok_or_else(|| err_at(c.span(), "missing rgb-list"))?;
                    let r = lower_expr(
                        child_by_binding(rgb, "r")
                            .ok_or_else(|| err_at(rgb.span(), "missing r"))?,
                    )?;
                    let g = lower_expr(
                        child_by_binding(rgb, "g")
                            .ok_or_else(|| err_at(rgb.span(), "missing g"))?,
                    )?;
                    let b = lower_expr(
                        child_by_binding(rgb, "b")
                            .ok_or_else(|| err_at(rgb.span(), "missing b"))?,
                    )?;
                    ColorSpec::Rgb(r, g, b)
                }
                Some("named") => {
                    let qw = child_by_rule(c, "quoted-word")
                        .ok_or_else(|| err_at(c.span(), "missing color name"))?;
                    ColorSpec::Named(qw.text().trim_start_matches('"').to_ascii_lowercase())
                }
                Some("index") => {
                    let e = child_by_rule(c, "expr")
                        .ok_or_else(|| err_at(c.span(), "missing color index"))?;
                    ColorSpec::Index(lower_expr(e)?)
                }
                _ => return Err(err_at(c.span(), "invalid SETPENCOLOR argument")),
            };
            StmtKind::SetPenColor(spec)
        }
        Some("unary") => {
            let s = child_by_rule(node, "unary-cmd")
                .ok_or_else(|| err_at(node.span(), "missing unary-cmd"))?;
            let op = child_by_binding(s, "op")
                .ok_or_else(|| err_at(s.span(), "missing command keyword"))?;
            let arg = lower_expr(
                child_by_binding(s, "arg")
                    .ok_or_else(|| err_at(s.span(), "missing command argument"))?,
            )?;
            match op.element().alternative_name {
                Some("fd") => StmtKind::Forward(arg),
                Some("bk") => StmtKind::Back(arg),
                Some("rt") => StmtKind::Right(arg),
                Some("lt") => StmtKind::Left(arg),
                Some("setx") => StmtKind::SetX(arg),
                Some("sety") => StmtKind::SetY(arg),
                Some("seth") => StmtKind::SetHeading(arg),
                Some("setpensize") => StmtKind::SetPenSize(arg),
                _ => return Err(err_at(op.span(), "unknown unary Logo command")),
            }
        }
        Some("nullary") => {
            let s = child_by_rule(node, "nullary-cmd")
                .ok_or_else(|| err_at(node.span(), "missing nullary-cmd"))?;
            match s.element().alternative_name {
                Some("pu") => StmtKind::PenUp,
                Some("pd") => StmtKind::PenDown,
                Some("home") => StmtKind::Home,
                Some("cs") => StmtKind::ClearScreen,
                Some("clean") => StmtKind::Clean,
                Some("ht") => StmtKind::HideTurtle,
                Some("st") => StmtKind::ShowTurtle,
                _ => return Err(err_at(s.span(), "unknown nullary Logo command")),
            }
        }
        Some("print") => {
            let s = child_by_rule(node, "print-stmt")
                .ok_or_else(|| err_at(node.span(), "missing print-stmt"))?;
            let a = child_by_binding(s, "arg")
                .ok_or_else(|| err_at(s.span(), "missing PRINT argument"))?;
            let arg = match a.element().alternative_name {
                Some("word") => {
                    let qw = child_by_rule(a, "quoted-word")
                        .ok_or_else(|| err_at(a.span(), "missing quoted word"))?;
                    PrintArg::Text(qw.text().trim_start_matches('"').to_string())
                }
                Some("list") => {
                    let sl = child_by_rule(a, "string-list")
                        .ok_or_else(|| err_at(a.span(), "missing string list"))?;
                    let raw = sl.text();
                    let inner = raw[1..raw.len() - 1].trim();
                    PrintArg::Text(inner.to_string())
                }
                Some("expr") => {
                    let e = child_by_rule(a, "expr")
                        .ok_or_else(|| err_at(a.span(), "missing PRINT expr"))?;
                    PrintArg::Expr(lower_expr(e)?)
                }
                _ => return Err(err_at(a.span(), "invalid PRINT argument")),
            };
            StmtKind::Print(arg)
        }
        Some("output") => {
            let s = child_by_rule(node, "output-stmt")
                .ok_or_else(|| err_at(node.span(), "missing output-stmt"))?;
            let value = lower_expr(
                child_by_binding(s, "value")
                    .ok_or_else(|| err_at(s.span(), "missing OUTPUT value"))?,
            )?;
            StmtKind::Output(value)
        }
        Some("stop") => StmtKind::Stop,
        Some("call") => {
            let s = child_by_rule(node, "proc-call-stmt")
                .ok_or_else(|| err_at(node.span(), "missing proc-call-stmt"))?;
            let callee = child_by_binding(s, "callee")
                .ok_or_else(|| err_at(s.span(), "missing procedure name"))?;
            let mut args = Vec::new();
            for a in children_by_binding(s, "args") {
                let e = child_by_rule(a, "expr")
                    .ok_or_else(|| err_at(a.span(), "missing call argument expr"))?;
                args.push(lower_expr(e)?);
            }
            StmtKind::Call {
                callee: norm(callee.text()),
                args,
            }
        }
        _ => return Err(err_at(node.span(), "invalid Logo statement")),
    };
    Ok(Stmt { kind, range })
}

fn lower_expr(node: SyntaxNode<'_, '_, '_>) -> Result<Expr, ParseError> {
    let range = node.span().start..node.span().end;
    match node.element().alternative_name {
        Some("rel") => {
            let lhs = lower_arith(
                child_by_binding(node, "lhs")
                    .ok_or_else(|| err_at(node.span(), "missing relational lhs"))?,
            )?;
            let op_node = child_by_binding(node, "op")
                .ok_or_else(|| err_at(node.span(), "missing relational op"))?;
            let op = match op_node.element().alternative_name {
                Some("eq") => RelOp::Eq,
                Some("ne") => RelOp::Ne,
                Some("lt") => RelOp::Lt,
                Some("le") => RelOp::Le,
                Some("gt") => RelOp::Gt,
                Some("ge") => RelOp::Ge,
                _ => return Err(err_at(op_node.span(), "unknown relational op")),
            };
            let rhs = lower_arith(
                child_by_binding(node, "rhs")
                    .ok_or_else(|| err_at(node.span(), "missing relational rhs"))?,
            )?;
            Ok(Expr {
                kind: ExprKind::Rel {
                    op,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
                range,
            })
        }
        Some("arith") => {
            let a =
                child_by_rule(node, "arith").ok_or_else(|| err_at(node.span(), "missing arith"))?;
            lower_arith(a)
        }
        _ => Err(err_at(node.span(), "invalid Logo expression")),
    }
}

fn lower_arith(node: SyntaxNode<'_, '_, '_>) -> Result<Expr, ParseError> {
    let range = node.span().start..node.span().end;
    match node.element().alternative_name {
        Some("add") | Some("sub") => {
            let op = if node.element().alternative_name == Some("add") {
                BinOp::Add
            } else {
                BinOp::Sub
            };
            let lhs = lower_arith(
                child_by_binding(node, "lhs")
                    .ok_or_else(|| err_at(node.span(), "missing add/sub lhs"))?,
            )?;
            let rhs = lower_term(
                child_by_binding(node, "rhs")
                    .ok_or_else(|| err_at(node.span(), "missing add/sub rhs"))?,
            )?;
            Ok(Expr {
                kind: ExprKind::Binary {
                    op,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
                range,
            })
        }
        Some("unary") => {
            let u = child_by_rule(node, "unary-expr")
                .ok_or_else(|| err_at(node.span(), "missing unary-expr"))?;
            let inner = lower_term(
                child_by_binding(u, "value")
                    .ok_or_else(|| err_at(u.span(), "missing unary operand"))?,
            )?;
            match u.element().alternative_name {
                Some("neg") => Ok(Expr {
                    kind: ExprKind::Neg(Box::new(inner)),
                    range,
                }),
                Some("pos") => Ok(inner),
                _ => Err(err_at(u.span(), "unknown unary operator")),
            }
        }
        Some("term") => {
            let t =
                child_by_rule(node, "term").ok_or_else(|| err_at(node.span(), "missing term"))?;
            lower_term(t)
        }
        _ => Err(err_at(node.span(), "invalid arithmetic expression")),
    }
}

fn lower_term(node: SyntaxNode<'_, '_, '_>) -> Result<Expr, ParseError> {
    let range = node.span().start..node.span().end;
    match node.element().alternative_name {
        Some("mul") | Some("div") => {
            let op = if node.element().alternative_name == Some("mul") {
                BinOp::Mul
            } else {
                BinOp::Div
            };
            let lhs = lower_term(
                child_by_binding(node, "lhs")
                    .ok_or_else(|| err_at(node.span(), "missing mul/div lhs"))?,
            )?;
            let rhs = lower_factor(
                child_by_binding(node, "rhs")
                    .ok_or_else(|| err_at(node.span(), "missing mul/div rhs"))?,
            )?;
            Ok(Expr {
                kind: ExprKind::Binary {
                    op,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
                range,
            })
        }
        Some("factor") => {
            let f = child_by_rule(node, "factor")
                .ok_or_else(|| err_at(node.span(), "missing factor"))?;
            lower_factor(f)
        }
        _ => Err(err_at(node.span(), "invalid term")),
    }
}

fn lower_factor(node: SyntaxNode<'_, '_, '_>) -> Result<Expr, ParseError> {
    let range = node.span().start..node.span().end;
    match node.element().alternative_name {
        Some("paren") => {
            let mut inner = lower_expr(
                child_by_binding(node, "inner")
                    .ok_or_else(|| err_at(node.span(), "missing parenthesized expr"))?,
            )?;
            inner.range = range;
            Ok(inner)
        }
        Some("math_fn") => {
            let mf = child_by_rule(node, "math-fn")
                .ok_or_else(|| err_at(node.span(), "missing math-fn"))?;
            let fn_kw = child_by_binding(mf, "fn_name")
                .ok_or_else(|| err_at(mf.span(), "missing math function name"))?;
            let arg = lower_factor(
                child_by_binding(mf, "arg")
                    .ok_or_else(|| err_at(mf.span(), "missing math function argument"))?,
            )?;
            if fn_kw.element().alternative_name == Some("minus") {
                return Ok(Expr {
                    kind: ExprKind::Neg(Box::new(arg)),
                    range,
                });
            }
            let op = match fn_kw.element().alternative_name {
                Some("sin") => MathOp::Sin,
                Some("cos") => MathOp::Cos,
                Some("sqrt") => MathOp::Sqrt,
                Some("abs") => MathOp::Abs,
                Some("int") => MathOp::Int,
                Some("round") => MathOp::Round,
                Some("random") => MathOp::Random,
                _ => return Err(err_at(fn_kw.span(), "unknown math function")),
            };
            Ok(Expr {
                kind: ExprKind::Math {
                    op,
                    arg: Box::new(arg),
                },
                range,
            })
        }
        Some("repcount") => Ok(Expr {
            kind: ExprKind::Repcount,
            range,
        }),
        Some("xcor") => Ok(Expr {
            kind: ExprKind::XCor,
            range,
        }),
        Some("ycor") => Ok(Expr {
            kind: ExprKind::YCor,
            range,
        }),
        Some("heading") => Ok(Expr {
            kind: ExprKind::Heading,
            range,
        }),
        Some("var") => {
            let v = child_by_rule(node, "var-ref")
                .ok_or_else(|| err_at(node.span(), "missing var-ref"))?;
            Ok(Expr {
                kind: ExprKind::Var(norm(v.text().trim_start_matches(':'))),
                range,
            })
        }
        Some("number") => {
            let n = child_by_rule(node, "number")
                .ok_or_else(|| err_at(node.span(), "missing number"))?;
            let val: f64 = n
                .text()
                .parse()
                .map_err(|_| err_at(n.span(), format!("invalid number '{}'", n.text())))?;
            Ok(Expr {
                kind: ExprKind::Number(val),
                range,
            })
        }
        _ => Err(err_at(
            node.span(),
            "expected number, :var, math fn, or '('",
        )),
    }
}
