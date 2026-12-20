//! Tiny BASIC AST (Dennis Allison PCC 1975 / DDJ Vol. 1 No. 1 1976, with computed GOTO/GOSUB).

use std::ops::Range;

/// A parsed Tiny BASIC program: ordered lines plus source text for spans.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BasicProgram {
    pub lines: Vec<Line>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub number: u16,
    pub stmt: Stmt,
    pub range: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stmt {
    Print(Vec<PrintItem>),
    If {
        lhs: Expr,
        op: RelOp,
        rhs: Expr,
        then_stmt: Box<Stmt>,
    },
    Goto(Expr),
    Gosub(Expr),
    Return,
    Input(Vec<u8>), // variable indices 0..26 ('A'..'Z')
    Let {
        var: u8, // 0..26 ('A'..'Z')
        expr: Expr,
    },
    End,
    Rem(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrintItem {
    Str(String),
    Expr(Expr),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelOp {
    Eq,
    Ne, // <> or ><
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
    Neg(Box<Expr>),
    Binary {
        op: BinOp,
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
