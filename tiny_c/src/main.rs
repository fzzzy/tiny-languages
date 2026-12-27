//! ANSI C89 CLI & interactive REPL running on `execution_tape`.

use execution_tape::disasm::disassemble;
use execution_tape::vm::Limits;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use tiny_c::compiler::compile_program;
use tiny_c::parser::parse_program;
use tiny_c::runtime::{CHostState, run_compiled};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args().skip(1);
    let mut disasm_only = false;
    let mut file_path: Option<PathBuf> = None;

    for arg in args {
        match arg.as_str() {
            "--help" | "-h" => {
                println!(
                    "tiny_c [--disasm] [FILE.c]\n\
                     Compiles an ANSI C89 (ISO C90) subset to execution_tape.\n\
                     With no FILE, opens an interactive C89 REPL (:quit to exit, :disasm to inspect bytecode)."
                );
                return Ok(());
            }
            "--disasm" => disasm_only = true,
            other => {
                if file_path.is_some() {
                    return Err(format!("unexpected argument: {other}").into());
                }
                file_path = Some(PathBuf::from(other));
            }
        }
    }

    if let Some(path) = file_path {
        let source = std::fs::read_to_string(&path)?;
        let parsed = parse_program(&source)?;
        let (compiled, entry) = compile_program(path.to_string_lossy(), &source, &parsed)?;
        if disasm_only {
            print!("{}", disassemble(&compiled.program));
            return Ok(());
        }
        let stdin = io::stdin();
        let stdout = io::stdout();
        let state = CHostState::new(stdin.lock(), stdout.lock(), &compiled.data_segment);
        let limits = Limits {
            fuel: 10_000_000,
            ..Limits::default()
        };
        let (code, _) = run_compiled(&compiled, entry, state, limits)?;
        if code != 0 {
            std::process::exit(code as i32);
        }
        return Ok(());
    }

    run_repl()
}

fn run_repl() -> Result<(), Box<dyn std::error::Error>> {
    println!("TINY C89 ON EXECUTION_TAPE (ANSI C89 / ISO C90 subset)");
    println!(
        "Enter C expressions, statements, or function/struct definitions; :quit to exit, :disasm for bytecode."
    );

    let mut decls = String::new();
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    let mut line = String::new();

    loop {
        print!("c89> ");
        stdout.flush()?;
        line.clear();
        if stdin.lock().read_line(&mut line)? == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed == ":quit" || trimmed == ":q" {
            break;
        }
        if trimmed == ":disasm" {
            let src = format!("{decls}\nint main(void) {{ return 0; }}\n");
            match parse_program(&src)
                .map_err(|e| e.to_string())
                .and_then(|p| compile_program("repl.c", &src, &p).map_err(|e| e.to_string()))
            {
                Ok((compiled, _)) => print!("{}", disassemble(&compiled.program)),
                Err(e) => println!("? {e}"),
            }
            continue;
        }

        // First try as a top-level declaration (function, struct, enum, typedef, global).
        let as_decl = format!("{decls}\n{trimmed}\nint main(void) {{ return 0; }}\n");
        if let Ok(parsed) = parse_program(&as_decl)
            && compile_program("repl.c", &as_decl, &parsed).is_ok()
        {
            decls.push_str(trimmed);
            decls.push('\n');
            println!("ok");
            continue;
        }

        // Otherwise evaluate as an expression or statement inside `main()`.
        let as_expr = format!(
            "{decls}\nint main(void) {{ printf(\"%d\\n\", (int)({trimmed})); return 0; }}\n"
        );
        let as_stmt = format!("{decls}\nint main(void) {{ {trimmed} return 0; }}\n");

        let candidate = if parse_program(&as_expr).is_ok() {
            as_expr
        } else {
            as_stmt
        };

        let parsed = match parse_program(&candidate) {
            Ok(p) => p,
            Err(e) => {
                println!("? {e}");
                continue;
            }
        };
        let (compiled, entry) = match compile_program("repl.c", &candidate, &parsed) {
            Ok(c) => c,
            Err(e) => {
                println!("? {e}");
                continue;
            }
        };
        let state = CHostState::new(io::empty(), io::stdout(), &compiled.data_segment);
        let limits = Limits {
            fuel: 10_000_000,
            ..Limits::default()
        };
        if let Err(trap) = run_compiled(&compiled, entry, state, limits) {
            println!("? TRAP: {trap:?}");
        }
    }
    Ok(())
}
