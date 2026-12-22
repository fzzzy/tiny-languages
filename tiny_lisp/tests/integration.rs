use tiny_lisp::compiler::compile_program;
use tiny_lisp::parser::{compiled_grammar, parse_program};
use tiny_lisp::runtime::run_source_captured;

#[test]
fn seven_primitives_and_dotted_pairs() {
    let (_, v1) = run_source_captured("(CAR (CONS 'A '(B C)))").unwrap();
    assert_eq!(v1, "A");

    let (_, v2) = run_source_captured("(CDR (CONS 'A 'B))").unwrap();
    assert_eq!(v2, "B");

    let (_, v3) = run_source_captured("(CONS 'A 'B)").unwrap();
    assert_eq!(v3, "(A . B)");

    let (_, v4) =
        run_source_captured("(LIST (ATOM 'A) (ATOM '(A)) (EQ 'X 'X) (EQ 'X 'Y))").unwrap();
    assert_eq!(v4, "(T NIL T NIL)");
}

#[test]
fn lambda_closures_and_mccarthy_label_recursion() {
    // Immediate LAMBDA application + lexical closure
    let (_, v1) = run_source_captured("(((LAMBDA (X) (LAMBDA (Y) (PLUS X Y))) 10) 32)").unwrap();
    assert_eq!(v1, "42");

    // Classic McCarthy `(LABEL name (LAMBDA ...))` recursive factorial!
    let src = "\
((LABEL FACT (LAMBDA (N)
               (COND ((ZEROP N) 1)
                     (T (TIMES N (FACT (SUB1 N)))))))
 6)
";
    let (_, v2) = run_source_captured(src).unwrap();
    assert_eq!(v2, "720");
}

#[test]
fn lisp15_define_and_defun() {
    let src = "\
(DEFINE ((SQUARE (LAMBDA (X) (TIMES X X)))
         (SUMSQ  (LAMBDA (A B) (PLUS (SQUARE A) (SQUARE B))))))
(DEFUN FIB (N)
  (COND ((LESSP N 2) N)
        (T (PLUS (FIB (SUB1 N)) (FIB (DIFFERENCE N 2))))))
(LIST (SUMSQ 3 4) (FIB 10))
";
    let (_, v) = run_source_captured(src).unwrap();
    assert_eq!(v, "(25 55)");
}

#[test]
fn mccarthy_1960_metacircular_eval_and_source_map() {
    let src = include_str!("../examples/metacircular.lisp");
    let exprs = parse_program(src).unwrap();
    let (compiled, _) = compile_program("metacircular.lisp", src, &exprs).unwrap();
    assert!(compiled.source_map.bind(&compiled.program).is_ok());

    let (out, last) = run_source_captured(src).unwrap();
    assert_eq!(out, "(A M (A M C) D)\n");
    assert_eq!(last, "(A M (A M C) D)");

    assert!(!compiled_grammar().effective_rules().is_empty());
}

#[test]
fn lisp15_1962_wang_propositional_theorem_prover() {
    let src = include_str!("../examples/wang_prover.lisp");
    let exprs = parse_program(src).unwrap();
    let (compiled, _) = compile_program("wang_prover.lisp", src, &exprs).unwrap();
    assert!(compiled.source_map.bind(&compiled.program).is_ok());

    let (out, last) = run_source_captured(src).unwrap();
    assert_eq!(out, "T\nT\nNIL\nT\n");
    assert_eq!(last, "T");
}

#[test]
fn mccarthy_1960_symbolic_differentiation() {
    let src = include_str!("../examples/diff.lisp");
    let exprs = parse_program(src).unwrap();
    let (compiled, _) = compile_program("diff.lisp", src, &exprs).unwrap();
    assert!(compiled.source_map.bind(&compiled.program).is_ok());

    let (out, last) = run_source_captured(src).unwrap();
    assert_eq!(out, "(PLUS (PLUS X X) 3)\n");
    assert_eq!(last, "(PLUS (PLUS X X) 3)");
}

#[test]
fn mccarthy_1960_classics_ff_subst_flatten_quicksort() {
    let src = include_str!("../examples/classic_1960.lisp");
    let exprs = parse_program(src).unwrap();
    let (compiled, _) = compile_program("classic_1960.lisp", src, &exprs).unwrap();
    assert!(compiled.source_map.bind(&compiled.program).is_ok());

    let (out, last) = run_source_captured(src).unwrap();
    assert_eq!(
        out,
        "A\n(A ((X . Y) C) (X . Y))\n(1 2 3 4 5)\n(1 2 3 4 5 6 7 8 9)\n"
    );
    assert_eq!(last, "(1 2 3 4 5 6 7 8 9)");
}

#[test]
fn cli_and_repl_coverage() {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let bin = env!("CARGO_BIN_EXE_tiny_lisp");
    let help = Command::new(bin).arg("--help").output().unwrap();
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("tiny_lisp"));

    let bad = Command::new(bin)
        .args(["a.lisp", "b.lisp"])
        .output()
        .unwrap();
    assert!(!bad.status.success());

    let ex = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/metacircular.lisp");
    let dis = Command::new(bin).args(["--disasm", ex]).output().unwrap();
    assert!(dis.status.success());

    let run = Command::new(bin).arg(ex).output().unwrap();
    assert!(run.status.success());

    let mut child = Command::new(bin)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let repl_input = "\n(DEFUN SQ (X) (* X X))\n(SQ 7)\n(BAD\n(UNKNOWN_FN 1)\nBYE\n";
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(repl_input.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("49"));
}
