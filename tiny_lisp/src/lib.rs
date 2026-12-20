//! McCarthy LISP 1.5 (1960 / 1962) parsed with `interloko_grammar` (soon `arbeto`)
//! and compiled directly to verified `execution_tape` bytecode.

pub mod ast;
pub mod compiler;
pub mod parser;
pub mod runtime;
