//! Tiny BASIC (Dennis Allison, PCC 1975 / DDJ Vol. 1 No. 1 1976) compiled
//! directly to Bruce's `execution_tape` register VM (literal and computed GOTO / GOSUB).

pub mod ast;
pub mod compiler;
pub mod parser;
pub mod runtime;
