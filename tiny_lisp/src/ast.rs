//! LISP 1.5 S-expression AST (McCarthy 1960 / LISP 1.5 Programmer's Manual 1962).

use std::fmt;
use std::ops::Range;

/// A parsed S-expression with its exact byte span in source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SExpr {
    pub kind: SExprKind,
    pub range: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SExprKind {
    Nil,
    Symbol(String),
    Int(i64),
    Cons(Box<SExpr>, Box<SExpr>),
}

impl SExpr {
    pub fn as_list(&self) -> Option<Vec<&SExpr>> {
        let mut out = Vec::new();
        let mut cur = self;
        loop {
            match &cur.kind {
                SExprKind::Nil => return Some(out),
                SExprKind::Cons(car, cdr) => {
                    out.push(car.as_ref());
                    cur = cdr.as_ref();
                }
                _ => return None,
            }
        }
    }

    pub fn as_symbol(&self) -> Option<&str> {
        match &self.kind {
            SExprKind::Symbol(s) => Some(s.as_str()),
            _ => None,
        }
    }
}

impl fmt::Display for SExpr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            SExprKind::Nil => write!(f, "NIL"),
            SExprKind::Symbol(s) => write!(f, "{s}"),
            SExprKind::Int(n) => write!(f, "{n}"),
            SExprKind::Cons(car, cdr) => {
                write!(f, "({car}")?;
                let mut cur = cdr.as_ref();
                loop {
                    match &cur.kind {
                        SExprKind::Nil => return write!(f, ")"),
                        SExprKind::Cons(a, d) => {
                            write!(f, " {a}")?;
                            cur = d.as_ref();
                        }
                        _ => return write!(f, " . {cur})"),
                    }
                }
            }
        }
    }
}
