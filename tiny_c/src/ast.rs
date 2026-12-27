//! Abstract syntax tree for the ANSI C89 subset compiled by `tiny_c`.

use std::ops::Range;

/// A parsed C89 translation unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CProgram {
    pub items: Vec<ExternalDecl>,
}

/// Top-level declarations in a translation unit (C89 §3.7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExternalDecl {
    FuncDef(FuncDef),
    FuncProto(FuncProto),
    GlobalVar(VarDecl),
    StructDef(StructDef),
    EnumDef(EnumDef),
    Typedef(TypedefDecl),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeSpec {
    pub base: BaseType,
    pub pointers: usize,
}

impl TypeSpec {
    pub fn int() -> Self {
        Self {
            base: BaseType::Int { signed: true },
            pointers: 0,
        }
    }

    pub fn char_ptr() -> Self {
        Self {
            base: BaseType::Char { signed: true },
            pointers: 1,
        }
    }

    pub fn is_void(&self) -> bool {
        self.pointers == 0 && matches!(self.base, BaseType::Void)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BaseType {
    Void,
    Char { signed: bool },
    Short { signed: bool },
    Int { signed: bool },
    Long { signed: bool },
    Struct(String),
    Enum(String),
    TypedefName(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructField {
    pub ty: TypeSpec,
    pub name: String,
    pub array_dims: Vec<Option<Expr>>,
    pub range: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructDef {
    pub name: String,
    pub fields: Vec<StructField>,
    pub range: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnumItem {
    pub name: String,
    pub value: Option<Expr>,
    pub range: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnumDef {
    pub name: Option<String>,
    pub items: Vec<EnumItem>,
    pub range: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedefDecl {
    pub ty: TypeSpec,
    pub alias: String,
    pub array_dims: Vec<Option<Expr>>,
    pub range: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Param {
    pub ty: TypeSpec,
    pub name: String,
    pub is_array: bool,
    pub range: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FuncProto {
    pub ret: TypeSpec,
    pub name: String,
    pub params: Vec<Param>,
    pub range: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FuncDef {
    pub ret: TypeSpec,
    pub name: String,
    pub params: Vec<Param>,
    pub body: Block,
    pub range: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VarDecl {
    pub ty: TypeSpec,
    pub name: String,
    pub array_dims: Vec<Option<Expr>>,
    pub init: Option<Initializer>,
    pub range: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Initializer {
    Expr(Expr),
    List(Vec<Expr>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub items: Vec<BlockItem>,
    pub range: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockItem {
    Decl(Vec<VarDecl>),
    Stmt(Box<Stmt>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stmt {
    pub kind: StmtKind,
    pub range: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StmtKind {
    Block(Block),
    Expr(Expr),
    Empty,
    If {
        cond: Expr,
        then_branch: Box<Stmt>,
        else_branch: Option<Box<Stmt>>,
    },
    While {
        cond: Expr,
        body: Box<Stmt>,
    },
    DoWhile {
        body: Box<Stmt>,
        cond: Expr,
    },
    For {
        init: Option<Expr>,
        cond: Option<Expr>,
        step: Option<Expr>,
        body: Box<Stmt>,
    },
    Switch {
        cond: Expr,
        clauses: Vec<SwitchClause>,
    },
    Return(Option<Expr>),
    Break,
    Continue,
    Goto(String),
    Label {
        name: String,
        body: Box<Stmt>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SwitchClause {
    Case {
        value: Expr,
        stmts: Vec<Stmt>,
        range: Range<usize>,
    },
    Default {
        stmts: Vec<Stmt>,
        range: Range<usize>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expr {
    pub kind: ExprKind,
    pub range: Range<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssignOp {
    Eq,
    AddEq,
    SubEq,
    MulEq,
    DivEq,
    ModEq,
    ShlEq,
    ShrEq,
    AndEq,
    XorEq,
    OrEq,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Shl,
    Shr,
    BitAnd,
    BitXor,
    BitOr,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    LogAnd,
    LogOr,
    Comma,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Addr,
    Deref,
    Pos,
    Neg,
    BitNot,
    LogNot,
    PreInc,
    PreDec,
    PostInc,
    PostDec,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExprKind {
    IntLit(i64),
    StringLit(String),
    Ident(String),
    Unary {
        op: UnaryOp,
        operand: Box<Expr>,
    },
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    Assign {
        op: AssignOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    Ternary {
        cond: Box<Expr>,
        then_e: Box<Expr>,
        else_e: Box<Expr>,
    },
    Call {
        callee: String,
        args: Vec<Expr>,
    },
    IndirectCall {
        callee: Box<Expr>,
        args: Vec<Expr>,
    },
    Index {
        base: Box<Expr>,
        index: Box<Expr>,
    },
    Member {
        base: Box<Expr>,
        field: String,
        via_ptr: bool,
    },
    Cast {
        ty: TypeSpec,
        value: Box<Expr>,
    },
    SizeofType(TypeSpec),
    SizeofExpr(Box<Expr>),
}
