//! Forth-2012 Core subset AST.

use std::ops::Range;

/// A parsed Forth program: top-level declarations, colon definitions, and
/// top-level executable forms in source order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForthProgram {
    pub items: Vec<TopItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TopItem {
    ColonDef {
        name: String,
        body: Vec<Node>,
        immediate: bool,
        range: Range<usize>,
    },
    Variable {
        name: String,
        range: Range<usize>,
    },
    Constant {
        name: String,
        range: Range<usize>,
    },
    Create {
        name: String,
        range: Range<usize>,
    },
    Exec(Node),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub kind: NodeKind,
    pub range: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NodeKind {
    Number(i64),
    /// `." text"` — print string literal immediately.
    DotQuote(String),
    /// `S" text"` — push `( addr u )` of string bytes in memory.
    SQuote(String),
    /// `' NAME` or `['] NAME` — push execution token of `NAME`.
    Tick(String),
    /// `POSTPONE NAME` — compile-time postponement of `NAME`.
    Postpone(String),
    /// `[ ... ]` — switch to interpret state during compilation, evaluate body, resume compiling.
    BracketEval(Vec<Node>),
    /// Ordinary word invocation (primitive, user word, variable, constant, or RECURSE/EXIT/LEAVE).
    Word(String),
    /// `IF then_body [ELSE else_body] THEN`
    If {
        then_body: Vec<Node>,
        else_body: Vec<Node>,
    },
    /// `BEGIN body UNTIL` (loop while top-of-stack is 0)
    BeginUntil {
        body: Vec<Node>,
    },
    /// `BEGIN body AGAIN` (infinite loop until EXIT)
    BeginAgain {
        body: Vec<Node>,
    },
    /// `BEGIN cond WHILE body REPEAT`
    BeginWhileRepeat {
        cond: Vec<Node>,
        body: Vec<Node>,
    },
    /// `BEGIN cond1 WHILE cond2 WHILE body REPEAT after [ELSE else_body] THEN`
    BeginMultiWhile {
        cond1: Vec<Node>,
        cond2: Vec<Node>,
        body: Vec<Node>,
        after: Vec<Node>,
        else_body: Vec<Node>,
    },
    /// `DO body LOOP` or `DO body +LOOP`
    DoLoop {
        body: Vec<Node>,
        plus: bool,
    },
}
