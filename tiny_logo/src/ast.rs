//! Logo AST (UCBLogo-inspired turtle graphics subset).

use std::ops::Range;

/// A parsed Logo program: procedure definitions (`TO ... END`) and top-level
/// executable statements.
#[derive(Debug, Clone, PartialEq)]
pub struct LogoProgram {
    pub procs: Vec<ProcDef>,
    pub stmts: Vec<Stmt>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProcDef {
    pub name: String,
    pub params: Vec<String>,
    pub body: Vec<Stmt>,
    pub range: Range<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stmt {
    pub kind: StmtKind,
    pub range: Range<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StmtKind {
    Forward(Expr),
    Back(Expr),
    Right(Expr),
    Left(Expr),
    PenUp,
    PenDown,
    Home,
    ClearScreen,
    Clean,
    HideTurtle,
    ShowTurtle,
    SetXY(Expr, Expr),
    SetX(Expr),
    SetY(Expr),
    SetHeading(Expr),
    SetPenColor(ColorSpec),
    SetPenSize(Expr),
    Arc {
        angle: Expr,
        radius: Expr,
    },
    Make {
        name: String,
        value: Expr,
    },
    Repeat {
        count: Expr,
        body: Vec<Stmt>,
    },
    If {
        cond: Expr,
        then_body: Vec<Stmt>,
    },
    IfElse {
        cond: Expr,
        then_body: Vec<Stmt>,
        else_body: Vec<Stmt>,
    },
    Print(PrintArg),
    Output(Expr),
    Stop,
    Call {
        callee: String,
        args: Vec<Expr>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum ColorSpec {
    /// UCBLogo palette index `0..=15` (expression evaluated at runtime).
    Index(Expr),
    /// Named color like `"red`, `"blue`, `"gold`, etc.
    Named(String),
    /// `[r g b]` with channels `0..=255` (or `0..=100`? We use standard `0..=255`).
    Rgb(Expr, Expr, Expr),
}

#[derive(Debug, Clone, PartialEq)]
pub enum PrintArg {
    Text(String),
    Expr(Expr),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub range: Range<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExprKind {
    Number(f64),
    Var(String),
    Repcount,
    XCor,
    YCor,
    Heading,
    Neg(Box<Expr>),
    Math {
        op: MathOp,
        arg: Box<Expr>,
    },
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    Rel {
        op: RelOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MathOp {
    Sin,
    Cos,
    Sqrt,
    Abs,
    Int,
    Round,
    Random,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}
