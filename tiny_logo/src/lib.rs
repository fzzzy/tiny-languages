//! UCBLogo-inspired Logo turtle graphics compiler parsed with `arbeto`,
//! compiled directly to verified `execution_tape` bytecode, and rendered
//! to standalone PNG or SVG images.

pub mod ast;
pub mod compiler;
pub mod parser;
pub mod runtime;
