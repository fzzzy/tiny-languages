//! Compile each language's own grammar into its Cargo output directory.
use arbeto::{Grammar, codegen};
use std::{env, error::Error, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn Error>> {
    let language = env::var("CARGO_PKG_NAME")?;
    let path = format!("src/{language}.arbeto");
    println!("cargo::rerun-if-changed={path}");
    let source = fs::read_to_string(&path)?;
    let grammar = Grammar::compile(&source).map_err(|err| format!("{path}: {err}"))?;
    let out = PathBuf::from(env::var("OUT_DIR")?);

    // BASIC frames a program into numbered lines so later lines can replace
    // or delete earlier ones. The other languages parse a complete program.
    let root = if language == "tiny_basic" {
        "line"
    } else {
        "program"
    };
    fs::write(out.join("parser.rs"), codegen::parser(&grammar, root)?)?;

    // Both readers distinguish the empty list from a nonempty list with
    // an optional dotted tail. Only generate views for the branches we use.
    let list = match language.as_str() {
        "tiny_lisp" => "list-expr",
        "tiny_scheme" => "list-datum",
        _ => return Ok(()),
    };
    fs::write(
        out.join("cons.rs"),
        codegen::bindings(&grammar, list, Some("cons"))?,
    )?;
    fs::write(
        out.join("dotted.rs"),
        codegen::bindings(&grammar, "dotted-tail", None)?,
    )?;
    Ok(())
}
