//! R7RS-small Scheme datum AST.

use std::ops::Range;

/// A parsed Scheme datum with its exact byte span in source.
#[derive(Debug, Clone, PartialEq)]
pub struct Datum {
    pub kind: DatumKind,
    pub range: Range<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DatumKind {
    Nil,
    Bool(bool),
    Char(char),
    Int(i64),
    Float(f64),
    NumLit(String),
    Str(String),
    Symbol(String),
    Cons(Box<Datum>, Box<Datum>),
    Vector(Vec<Datum>),
    Bytevector(Vec<u8>),
}

impl Datum {
    pub fn as_list(&self) -> Option<Vec<&Datum>> {
        let mut out = Vec::new();
        let mut cur = self;
        loop {
            match &cur.kind {
                DatumKind::Nil => return Some(out),
                DatumKind::Cons(a, d) => {
                    out.push(a.as_ref());
                    cur = d.as_ref();
                }
                _ => return None,
            }
        }
    }

    pub fn as_symbol(&self) -> Option<&str> {
        match &self.kind {
            DatumKind::Symbol(s) => Some(s.as_str()),
            _ => None,
        }
    }
}
