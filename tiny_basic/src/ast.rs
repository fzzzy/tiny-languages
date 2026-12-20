//! Tiny BASIC AST supporting Dennis Allison's Tiny BASIC (DDJ Vol. 1 No. 1, 1976)
//! and Li-Chen Wang's Palo Alto Tiny BASIC (DDJ Vol. 1 No. 5, 1976):
//! relational expressions (`1`/`0`), multi-assignment LET, computed GOTO/GOSUB,
//! multi-statement lines, FOR/NEXT/STEP, `@(i)` array, RND/ABS/SIZE functions,
//! PRINT `,`/`;`/`#width`/trailing-suppress, optional THEN, and STOP.

use std::ops::Range;

/// A parsed Tiny BASIC program: ordered lines plus source spans.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BasicProgram {
    pub lines: Vec<Line>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub number: u16,
    /// One or more statements on the line (separated by `;` or `:` in PATB).
    pub stmts: Vec<Stmt>,
    pub range: Range<usize>,
}

/// Assignment / INPUT target: either a scalar variable `A..Z` or array slot `@(expr)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LValue {
    Var(u8),
    Array(Expr),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stmt {
    Print {
        items: Vec<PrintElem>,
        newline: bool,
    },
    /// `IF <expr> [THEN] <stmts>` — executes `then_stmts` iff `<expr> != 0`.
    /// (Relational operators `=`, `#`, `<>`, `><`, `<`, `<=`, `>`, `>=` are
    /// first-class binary expressions evaluating to `1` or `0`, per PATB!)
    If {
        cond: Expr,
        then_stmts: Vec<Stmt>,
    },
    Goto(Expr),
    Gosub(Expr),
    Return,
    Input(Vec<InputItem>),
    /// One or more comma-separated assignments (`LET A=1, B=2` or `P=0, Q=1`).
    Let(Vec<(LValue, Expr)>),
    For {
        var: u8,
        start: Expr,
        limit: Expr,
        step: Option<Expr>,
    },
    Next(u8),
    End,
    Stop,
    Rem(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrintElem {
    Str(String),
    Expr(Expr),
    /// Comma separator: advance to next tab zone.
    Tab,
    /// `#n` field width specifier for subsequent numeric outputs in this PRINT.
    Width(Expr),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputItem {
    Prompt(String),
    Target(LValue),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelOp {
    Eq,
    Ne, // <> or >< or #
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expr {
    pub kind: ExprKind,
    pub range: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExprKind {
    Number(i16),
    Var(u8),
    /// Palo Alto Tiny BASIC single array `@(index)`.
    Array(Box<Expr>),
    /// `RND(expr)` -> random integer in `1..=expr`.
    Rnd(Box<Expr>),
    /// `ABS(expr)` -> absolute value (16-bit wrapped).
    Abs(Box<Expr>),
    /// `SIZE` -> available array/memory capacity.
    Size,
    Neg(Box<Expr>),
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    /// Relational comparison returning `1` (true) or `0` (false), per PATB.
    Rel {
        op: RelOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
}
