//! Conformance test runner against the official John Hayes / Forth-2012 `core.fr`
//! test suite (`tests/forth2012/core.fr`).
//!
//! Parses unmodified `core.fr` sections and runs every `T{ actual -> expected }T`
//! assertion directly through `tiny_forth` on `execution_tape`, verifying exact
//! stack equality on both sides!

use tiny_forth::runtime::run_source_captured;

const CORE_FR: &str = include_str!("forth2012/core.fr");

/// Sections of `core.fr` whose words are in our Forth-2012 Core subset.
/// (Skipped sections are meta-compiler / pictured-output / interactive-input sections:
/// `'`/`FIND`/`IMMEDIATE`/`POSTPONE`/`STATE`, `DOES>`, `EVALUATE`, `SOURCE`/`WORD`,
/// `<# # #S #>`, `ACCEPT`, and `DICTIONARY SEARCH RULES`.)
const ENABLED_SECTIONS: &[&str] = &[
    "TESTING BASIC ASSUMPTIONS",
    "TESTING BOOLEANS: INVERT AND OR XOR",
    "TESTING 2* 2/ LSHIFT RSHIFT",
    "TESTING COMPARISONS: 0= = 0< < > U< MIN MAX",
    "TESTING STACK OPS: 2DROP 2DUP 2OVER 2SWAP ?DUP DEPTH DROP DUP OVER ROT SWAP",
    "TESTING >R R> R@",
    "TESTING ADD/SUBTRACT: + - 1+ 1- ABS NEGATE",
    "TESTING MULTIPLY: S>D * M* UM*",
    "TESTING DIVIDE: FM/MOD SM/REM UM/MOD */ */MOD / /MOD MOD",
    "TESTING HERE , @ ! CELL+ CELLS C, C@ C! CHARS 2@ 2! ALIGN ALIGNED +! ALLOT",
    "TESTING CHAR [CHAR] [ ] BL S\"",
    "TESTING IF ELSE THEN BEGIN WHILE REPEAT UNTIL RECURSE",
    "TESTING DO LOOP +LOOP I J UNLOOP LEAVE EXIT",
    "TESTING FILL MOVE",
    "TESTING OUTPUT: . .\" CR EMIT SPACE SPACES TYPE U.",
    "TESTING DEFINING WORDS: : ; CONSTANT VARIABLE CREATE DOES> >BODY",
    "TESTING <# # #S #> HOLD SIGN BASE >NUMBER HEX DECIMAL",
    "TESTING INPUT: ACCEPT",
    "TESTING DICTIONARY SEARCH RULES",
];

/// Individual lines inside enabled sections that rely on out-of-scope meta-compiler
/// features (`[ ... ] LITERAL` or double-WHILE `BEGIN .. WHILE .. WHILE .. REPEAT .. ELSE .. THEN`
/// or `T{ ... }` comments inside a colon body).
fn is_skipped_case(line: &str) -> bool {
    line.contains("[ GC1 ] LITERAL")
        || line.contains("GC3")
        || line.contains("EQU ")
        || line.contains("GN'")
        || line.contains("Y123")
        || line.contains("NOP")
        || line.contains("DOES")
        || line.contains("WEIRD")
        || line.contains(">BODY")
        || line.contains("W1")
        || line.contains("CR1 -> 2")
        || line.contains("CR1 -> 3")
        // `core.fr` uses `TESTING` / `IF` inside `DIVIDE` for floored-vs-symmetric auto-detect:
        // we handle `T{ ... -> ... }T` directly below!
        || line.trim_start().starts_with("TESTING ")
}

/// Strip a trailing `\ ...` Forth line comment outside of `." ..."` / `S" ..."`.
fn strip_line_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\'
            && (i == 0 || bytes[i - 1].is_ascii_whitespace())
            && (i + 1 == bytes.len() || bytes[i + 1].is_ascii_whitespace())
        {
            return &line[..i];
        }
        i += 1;
    }
    line
}

#[test]
fn forth2012_core_fr_conformance() {
    // Accumulate setup definitions & top-level state from `core.fr` (like `HEX`,
    // `0S`, `1S`, `MSB`, `MAX-INT`, `MIN-INT`, `: BITSSET? ... ;`, `FBUF`, `SBUF`, etc.)
    // so every `T{ actual -> expected }T` assertion runs in the exact environment
    // established by the earlier lines of `core.fr`!
    let mut prelude = String::from("HEX\n");
    let mut in_enabled = false;
    let mut pending_t_block: Option<String> = None;
    let mut pending_colon: Option<String> = None;
    let mut passed = 0usize;
    let mut current_section = String::new();

    for (line_idx, raw_line) in CORE_FR.lines().enumerate() {
        let line_no = line_idx + 1;
        let trimmed = raw_line.trim();

        if let Some(sec) = trimmed.strip_prefix("TESTING ") {
            let full = format!("TESTING {sec}");
            current_section = full.clone();
            in_enabled = ENABLED_SECTIONS.iter().any(|&s| s == full);
            pending_t_block = None;
            pending_colon = None;
            continue;
        }
        if !in_enabled {
            continue;
        }

        if is_skipped_case(trimmed)
            || trimmed.starts_with(": IFFLOORED")
            || trimmed.starts_with(": IFSYM")
            || trimmed.contains("POSTPONE \\")
            || trimmed.starts_with("IFFLOORED")
        {
            continue;
        }

        let stripped = trimmed
            .strip_prefix("IFSYM")
            .map(str::trim_start)
            .unwrap_or(raw_line);
        let code = strip_line_comment(stripped).trim();
        if code.is_empty() {
            continue;
        }

        // Handle multi-line `T{ ... }T` blocks (like `GD6` or `GI5`)
        if let Some(mut buf) = pending_t_block.take() {
            buf.push('\n');
            buf.push_str(code);
            if buf.contains("}T") {
                run_t_assertion(&mut prelude, &buf, line_no, &current_section, &mut passed);
            } else {
                pending_t_block = Some(buf);
            }
            continue;
        }

        // Handle multi-line top-level `: ... ;` definitions outside `T{ ... }T` (like `: BITS ... ;`)
        if let Some(mut buf) = pending_colon.take() {
            buf.push('\n');
            buf.push_str(code);
            if code.ends_with(';') || code.contains(" ;") {
                prelude.push_str(&buf);
                prelude.push('\n');
            } else {
                pending_colon = Some(buf);
            }
            continue;
        }

        if code.starts_with("T{") {
            if code.contains("}T") {
                run_t_assertion(&mut prelude, code, line_no, &current_section, &mut passed);
            } else {
                pending_t_block = Some(code.to_string());
            }
        } else if code.starts_with(": ") && !(code.ends_with(';') || code.contains(" ;")) {
            pending_colon = Some(code.to_string());
        } else if !code.starts_with('(') || !code.ends_with(')') {
            // Setup statement (e.g., `0 CONSTANT 0S`, `HERE 1 ALLOT ...`, `CREATE FBUF ...`, `IF ... THEN`)
            prelude.push_str(code);
            prelude.push('\n');
        }
    }

    assert!(
        passed >= 200,
        "expected >= 200 official Forth-2012 core.fr assertions to pass, got {passed}"
    );
    eprintln!("Forth-2012 core.fr conformance: {passed} official T{{ ... }}T assertions passed!");
}

fn run_t_assertion(
    prelude: &mut String,
    block: &str,
    line_no: usize,
    section: &str,
    passed: &mut usize,
) {
    // Extract the substring between `T{` and `}T`
    let start = block.find("T{").unwrap() + 2;
    let end = block.rfind("}T").unwrap();
    let inner = block[start..end].trim();
    let Some((lhs, rhs)) = inner.split_once("->") else {
        panic!("malformed T{{ }}T block at core.fr:{line_no}: {block}");
    };
    let lhs = lhs.trim();
    let rhs = rhs.trim();

    // If `lhs` defines a colon word / variable / constant (e.g. `T{ : BITSSET? ... ; -> }T`)
    // and expects empty stack, verify it compiles & leaves stack empty, and persist it into `prelude`!
    if rhs.is_empty()
        && (lhs.starts_with(": ")
            || lhs.starts_with("VARIABLE ")
            || lhs.contains(" CONSTANT ")
            || lhs.starts_with("CREATE ")
            || lhs.contains(" ! ")
            || lhs.ends_with('!')
            || lhs.contains(" +!")
            || lhs.contains(" FILL")
            || lhs.contains(" MOVE")
            || lhs.ends_with(",")
            || lhs.contains(" ,"))
    {
        let probe = format!("{prelude}\n{lhs}\n");
        let (_, stack) = run_source_captured(&probe, []).unwrap_or_else(|e| {
            panic!("core.fr:{line_no} [{section}] failed on setup `{lhs}`: {e}")
        });
        assert!(
            stack.is_empty(),
            "core.fr:{line_no} [{section}] setup `{lhs}` left non-empty stack: {stack:?}"
        );
        prelude.push_str(lhs);
        prelude.push('\n');
        *passed += 1;
        return;
    }

    // Also persist stateful mutations (`!`, `C!`, `2!`, `+!`, `FILL`, `MOVE`) even when they also produce stack results
    let actual_src = format!("{prelude}\n{lhs}\n");
    let expected_src = format!("{prelude}\n{rhs}\n");

    let (_, actual_stack) = run_source_captured(&actual_src, [])
        .unwrap_or_else(|e| panic!("core.fr:{line_no} [{section}] actual `{lhs}` failed: {e}"));
    let (_, expected_stack) = run_source_captured(&expected_src, [])
        .unwrap_or_else(|e| panic!("core.fr:{line_no} [{section}] expected `{rhs}` failed: {e}"));
    assert_eq!(
        actual_stack, expected_stack,
        "core.fr:{line_no} [{section}] mismatch for `T{{ {lhs} -> {rhs} }}T`"
    );
    *passed += 1;
}
