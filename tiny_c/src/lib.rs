//! ANSI C89 (X3.159-1989 / ISO C90) subset compiler and REPL parsed with
//! `arbeto` and compiled directly to verified `execution_tape` bytecode with
//! exact `SourceMap` spans.

pub mod ast;
pub mod compiler;
pub mod parser;
pub mod runtime;
