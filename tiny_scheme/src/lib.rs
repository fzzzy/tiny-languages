//! R7RS-small Scheme subset parsed with `arbeto`
//! and compiled directly to verified `execution_tape` bytecode with proper tail calls.

pub mod ast;
pub mod compiler;
pub mod macros;
pub mod num;
pub mod parser;
pub mod reader;
pub mod runtime;
