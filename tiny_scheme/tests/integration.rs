use tiny_scheme::compiler::compile_program;
use tiny_scheme::parser::{compiled_grammar, parse_program};
use tiny_scheme::runtime::run_source_captured;

#[test]
fn lisp1_first_class_closures_and_set_bang() {
    let src = "\
(define (make-adder x)
  (lambda (y) (+ x y)))
(define add10 (make-adder 10))
(define (make-counter)
  (let ((n 0))
    (lambda () (set! n (+ n 1)) n)))
(define c (make-counter))
(list ((if #t + -) 3 4)
      (add10 32)
      (c) (c) (c))
";
    let (_, val) = run_source_captured(src).unwrap();
    assert_eq!(val, "(7 42 1 2 3)");
}

#[test]
fn proper_tail_calls_via_named_let_and_letrec() {
    // 2,000 tail-recursive steps would blow a non-TCO call stack,
    // but executes in O(1) VM stack frames via our trampoline!
    let src = "\
(define (sum-to n)
  (let loop ((i 0) (acc 0))
    (if (> i n) acc (loop (+ i 1) (+ acc i)))))
(define parity
  (letrec ((even? (lambda (n) (if (= n 0) #t (odd? (- n 1)))))
           (odd?  (lambda (n) (if (= n 0) #f (even? (- n 1))))))
    (list (even? 200) (odd? 200) (odd? 201))))
(cons (sum-to 2000) parity)
";
    let (_, val) = run_source_captured(src).unwrap();
    assert_eq!(val, "(2001000 #t #f #t)");
}

#[test]
fn variadic_lambda_apply_quasiquote_vectors_and_strings() {
    let src = "\
(define (sum-all first . rest)
  (apply + first rest))
(define xs '(2 3 4))
(define v #(10 20 30))
(vector-set! v 1 99)
(list (sum-all 1 2 3 4 5)
      `(1 ,@xs 5)
      (vector->list v)
      (string-append \"hello\" \" \" \"r7rs\")
      (cond ((zero? 1) 'no)
            ((even? 4) 'yes)
            (else 'other)))
";
    let (_, val) = run_source_captured(src).unwrap();
    assert_eq!(val, "(15 (1 2 3 4 5) (10 99 30) \"hello r7rs\" yes)");
}

#[test]
fn truthiness_only_false_is_falsy_and_let_star() {
    let src = "\
(let* ((a 10)
       (b (* a 2))
       (c (if '() 'nil-is-true 'bad))
       (d (if 0 'zero-is-true 'bad))
       (e (if #f 'bad 'false-is-false)))
  (list a b c d e))
";
    let (_, val) = run_source_captured(src).unwrap();
    assert_eq!(val, "(10 20 nil-is-true zero-is-true false-is-false)");
}

#[test]
fn sicp_demo_runs_and_source_map_binds() {
    let src = include_str!("../examples/sicp_demo.scm");
    let datums = parse_program(src).unwrap();
    let (compiled, _) = compile_program("sicp_demo.scm", src, &datums).unwrap();
    assert!(compiled.source_map.bind(&compiled.program).is_ok());

    let (out, _) = run_source_captured(src).unwrap();
    assert_eq!(
        out,
        "Squares: (1 4 9 16 25)\nCounter: 15 22\nSum 1..500: 125250\n"
    );
    assert!(!compiled_grammar().effective_rules().is_empty());
}

#[test]
fn cli_and_repl_coverage() {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let bin = env!("CARGO_BIN_EXE_tiny_scheme");
    let help = Command::new(bin).arg("--help").output().unwrap();
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("tiny_scheme"));

    let bad = Command::new(bin).args(["a.scm", "b.scm"]).output().unwrap();
    assert!(!bad.status.success());

    let ex = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/sicp_demo.scm");
    let dis = Command::new(bin).args(["--disasm", ex]).output().unwrap();
    assert!(dis.status.success());

    let run = Command::new(bin).arg(ex).output().unwrap();
    assert!(run.status.success());

    let mut child = Command::new(bin)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let repl_input = "\n(define (sq x) (* x x))\n(sq 9)\n(bad\n(define)\n(/ 1 0)\n(exit)\n";
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(repl_input.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("81"));

    // CLI file returning a non-void value (hits `println!("=> ...")`)
    let tmp_scm = std::env::temp_dir().join("tiny_scheme_val_test.scm");
    std::fs::write(
        &tmp_scm,
        "(+ 20 22)
",
    )
    .unwrap();
    let val_run = Command::new(bin).arg(&tmp_scm).output().unwrap();
    let _ = std::fs::remove_file(&tmp_scm);
    assert!(val_run.status.success());
    assert!(String::from_utf8_lossy(&val_run.stdout).contains("=> 42"));

    // EOF exit (no (exit))
    let eof = Command::new(bin).stdin(Stdio::null()).output().unwrap();
    assert!(eof.status.success());
}

#[test]
fn extra_r7rs_features_and_floats_coverage() {
    use tiny_scheme::compiler::compile_program;
    use tiny_scheme::parser::parse_program;
    use tiny_scheme::runtime::run_source_captured;

    let src = r#"
(define out '())
(when #t (set! out (cons 1 out)))
(when #f (set! out (cons 99 out)))
(unless #f (set! out (cons 2 out)))
(unless #t (set! out (cons 98 out)))
(if #f (set! out (cons 97 out)))
(if #t (set! out (cons 3 out)))

; Float arithmetic, division, quotient/remainder, comparisons, math
(define f1 (+ 1.5 2.5))
(define f2 (- 5.5 1.25))
(define f3 (- 2.5))
(define f4 (* 2.0 3.5))
(define f5 (/ 7 2))
(define f6 (/ 9.0 3.0))
(define f7 (abs -3.5))
(define q1 (quotient 17 5))
(define r1 (remainder 17 5))
(define ge1 (>= 5 5))
(define ge2 (>= 4 5))
(define fl1 (floor 3.7))
(define ce1 (ceiling 3.2))
(define tr1 (truncate -3.7))
(define rd1 (round 3.5))
(define in1 (inexact 7))
(define ex1 (exact 7.0))
(define sq1 (sqrt 2.0))
(define pw1 (expt 2.0 3.0))
(define in2 (inexact 3.5))
(define ex2 (exact 7))

; Strings & pairs & cxr
(define st1 (string? "abc"))
(define st2 (string? 42))
(define sl1 (string-length "hello"))
(define sc1 (string-copy "abcdef"))
(define sc2 (string-copy "abcdef" 2))
(define sb1 (substring "abcdef" 1 4))
(define pair (cons 10 20))
(set-car! pair 11)
(set-cdr! pair 22)
(define nested '((1 2) 3 4))
(define c1 (caar nested))
(define c2 (cdar nested))
(define c3 (caddr nested))

; Display / write formatting of procedures, apply, vectors, floats, nil
(display '())
(display f5)
(display #(1 2 3))
(display +)
(display apply)
(display (lambda (x) x))
(newline)

(list out f1 f2 f3 f4 f5 f6 f7 q1 r1 ge1 ge2 fl1 ce1 tr1 rd1 in1 ex1 in2 ex2
      (> sq1 1.4) pw1 st1 st2 sl1 sc1 sc2 sb1 pair c1 c2 c3)
"#;
    let (printed, val) = run_source_captured(src).unwrap();
    assert!(printed.contains("()"));
    assert!(printed.contains("7/2"));
    assert!(printed.contains("#(1 2 3)"));
    assert!(printed.contains("#<primitive:"));
    assert!(printed.contains("#<primitive:apply>"));
    assert!(printed.contains("#<procedure:"));
    assert!(val.contains("(3 2 1)"));
    assert!(val.contains("\"bcd\""));
    assert!(val.contains("(11 . 22)"));

    // Compile/parse error Display coverage
    for bad in [
        "(when #t)",
        "(unless #t)",
        "(if #t)",
        "(set! 1 2)",
        "(lambda 1 2)",
        "(define)",
    ] {
        let d = parse_program(bad).unwrap();
        let err = compile_program("bad.scm", bad, &d).err().unwrap();
        assert!(!err.to_string().is_empty());
    }
    let pe = parse_program("(").unwrap_err();
    assert!(!pe.to_string().is_empty());
}

#[test]
fn string_escape_sequences_coverage() {
    use tiny_scheme::runtime::run_source_captured;

    let src = r#"(define s "a\nb\rc\td\"e\\f\zg") (display s) (string-length s)"#;
    let (printed, val) = run_source_captured(src).unwrap();
    assert_eq!(printed, "a\nb\rc\td\"e\\fzg");
    assert_eq!(val, "13");
}

#[test]
fn malformed_scheme_syntax_and_overflow_errors() {
    use tiny_scheme::parser::parse_program;

    for bad in [
        "#z123",
        "\"unclosed string",
        "(1 2",
        "#(1 2",
        ")",
        "(1 . )",
        "(1 . 2 3)",
        "#z",
        "'",
    ] {
        let err = parse_program(bad).expect_err(&format!("expected parse error for {bad:?}"));
        assert!(!err.to_string().is_empty());
    }
}

#[test]
fn compiler_validation_errors_coverage() {
    use tiny_scheme::compiler::compile_program;
    use tiny_scheme::parser::parse_program;

    for bad in [
        "(lambda (1) 2)",
        "(lambda (x . 1) 2)",
        "(lambda (x))",
        "(define (f x))",
        "(cond (else))",
        "(1 . 2)",
        "(quote)",
        "(quote 1 2)",
        "(quasiquote)",
        "(quasiquote 1 2)",
        "(cond 1)",
        "(cond ())",
        "(case 1)",
        "(case 1 2)",
        "(case 1 ((1)))",
        "(lambda)",
        "(define x)",
        "(define x 1 2)",
        "(define (1 x) x)",
        "(define 42 1)",
        "(set! x)",
        "(set! x 1 2)",
        "(let)",
        "(let loop ((x 1)))",
        "(let*)",
        "(letrec)",
        "(let (1) 2)",
        "(let ((x)) 2)",
        "(let ((1 2)) 3)",
        "(let ((x 1) . 2) 3)",
        "(let loop 1 2)",
    ] {
        let datums = parse_program(bad).unwrap_or_else(|e| panic!("failed to parse {bad:?}: {e}"));
        let err = compile_program("bad.scm", bad, &datums)
            .err()
            .unwrap_or_else(|| panic!("expected compile error for {bad:?}"));
        assert!(!err.to_string().is_empty());
    }
}

#[test]
fn runtime_edge_cases_and_traps_coverage() {
    use tiny_scheme::runtime::run_source_captured;

    // Valid edge cases: unary `/`, exact int `/`, float `string->number`, mixed int-float `-`
    let (_, val) = run_source_captured(
        r#"(list (/ 4) (/ 2.0) (/ 12 3) (- 10 2.5) (string->number "3.5") (string->number "nope"))"#,
    )
    .unwrap();
    assert_eq!(val, "(1/4 0.5 4 7.5 3.5 #f)");

    // Runtime type, arity, and bounds traps across core primitives
    for trap_src in [
        "(/ 1 0)",
        "(/ 0)",
        "(quotient 1 0)",
        "(quotient 1)",
        "(remainder 1 0)",
        "(remainder 1)",
        "(car 42)",
        "(car)",
        "(cdr 42)",
        "(set-car! 42 1)",
        "(set-car! 42)",
        "(set-cdr! 42 1)",
        "(vector-ref #(1 2) 5)",
        "(vector-ref 42 0)",
        "(vector-ref #(1))",
        "(vector-set! #(1 2) 5 0)",
        "(vector-set! 42 0 1)",
        "(vector-set! #(1) 0)",
        "(vector->list 42)",
        "(vector->list)",
        "(list->vector 42)",
        "(string-length 42)",
        "(string-length)",
        "(string->number 42)",
        "(string->number)",
        "(substring 42 0 1)",
        "(substring \"abc\" 2 1)",
        "(substring \"abc\" 0 9)",
        "(substring)",
        "(string=? 42 \"a\")",
        "(string=? \"a\")",
        "(boolean=? 1 #t)",
        "(boolean=? #t)",
        "(symbol=? 1 'a)",
        "(symbol=? 'a)",
        "(member 1)",
        "(list-set! '(1 2) 5 9)",
        "(list-set! '(1 2) 0)",
        "(vector-copy 42)",
        "(vector-copy #(1 2) 5)",
        "(vector-copy! 42 0 #(1))",
        "(vector-copy! #(1) 0 #(1 2))",
        "(vector-fill! 42 0)",
        "(vector-fill! #(1 2) 0 5)",
        "(set! nonexistent 1)",
        "nonexistent",
        "((lambda (x) x) 1 2)",
        "(42 1)",
    ] {
        assert!(
            run_source_captured(trap_src).is_err(),
            "expected runtime trap for {trap_src:?}"
        );
    }
}

#[test]
fn remaining_scheme_edge_cases_and_prim_traps() {
    use tiny_scheme::runtime::run_source_captured;

    // Valid edge cases: 1-element cond clause, empty begin, bare (), mixed float+int,
    // string-ci=?, unequal string=?, integer floor/round, non-square int sqrt, lcm with 0,
    // empty append, assoc miss on empty/non-matching alist
    let (_, val) = run_source_captured(
        r#"
(begin)
(list
  (cond (42))
  ()
  (+ 1.5 2)
  (- 5.5 2)
  (* 2.5 4)
  (append)
  (string-ci=? "AbC" "abc")
  (string-ci=? "AbC" "xyz")
  (string=? "a" "b")
  (floor 5)
  (ceiling 5)
  (truncate 5)
  (round 5)
  (> (sqrt 2) 1.4)
  (lcm 0 5)
  (assoc 'z '((a 1) (b 2)))
  (member 'z '(a b))
  (list? '(1 2 . 3)))
"#,
    )
    .unwrap();
    assert!(
        val.contains("(42 () 3.5 3.5 10.0 () #t #f #f 5 5 5 5 #t 0 #f #f #f)"),
        "val={val}"
    );

    // Remaining arity, type, and bounds traps across primitives
    for trap_src in [
        "(apply +)",
        "((lambda (x y . rest) x) 1)",
        "(+ 1 \"a\")",
        "(quotient 1.5 2)",
        "(modulo 1)",
        "(modulo 1 0)",
        "(< 1)",
        "(zero?)",
        "(positive?)",
        "(negative?)",
        "(odd?)",
        "(even?)",
        "(abs)",
        "(not)",
        "(boolean?)",
        "(null?)",
        "(pair?)",
        "(list?)",
        "(symbol?)",
        "(number?)",
        "(integer?)",
        "(real?)",
        "(string?)",
        "(vector?)",
        "(procedure?)",
        "(eq? 1)",
        "(eqv? 1)",
        "(equal? 1)",
        "(cons 1)",
        "(cdr)",
        "(set-cdr! 1)",
        "(caar)",
        "(cadr)",
        "(cdar)",
        "(cddr)",
        "(caddr)",
        "(length)",
        "(reverse)",
        "(list-ref '(1))",
        "(list-ref '(1) -1)",
        "(list-ref '(1) 5)",
        "(list-tail '(1))",
        "(list-tail '(1) -1)",
        "(assoc 1)",
        "(member 9 '(1 . 2))",
        "(make-vector -1)",
        "(vector-length)",
        "(vector-length 1)",
        "(vector->list #(1 2) 3)",
        "(list->vector)",
        "(string-append 1)",
        "(number->string)",
        "(symbol->string)",
        "(symbol->string 1)",
        "(string->symbol)",
        "(string->symbol 1)",
        "(display)",
        "(write)",
        "(boolean=? #t 1)",
        "(symbol=? 'a 1)",
        "(string=? \"a\" 1)",
        "(memq 1)",
        "(memq 9 '(1 . 2))",
        "(assq 1)",
        "(make-list -1)",
        "(list-set! '(1 2) -1 9)",
        "(list-set! '(1 . 2) 1 9)",
        "(list-copy)",
        "(exact?)",
        "(inexact?)",
        "(exact)",
        "(inexact)",
        "(floor)",
        "(sqrt)",
        "(expt 2)",
        "(vector-copy)",
        "(vector-copy! #(1) 0)",
        "(vector-copy! #(1) 0 42)",
        "(vector-copy! #(1 2) 0 #(3) 5)",
        "(vector-fill! #(1))",
        "(vector-append 42)",
        "(string-copy)",
    ] {
        assert!(
            run_source_captured(trap_src).is_err(),
            "expected runtime trap for Scheme {trap_src:?}"
        );
    }
}

#[test]
fn tail_calls_through_and_and_or() {
    // R7RS 3.5 requires the last expression of `and` and `or` to be in tail context
    // (as used by `all?` in R7RS 6.14 when walking >64 environment variables on CI!).
    let src = r#"
(define (all? pred ls)
  (or (null? ls) (and (pred (car ls)) (all? pred (cdr ls)))))
(define (make-n n acc)
  (if (= n 0) acc (make-n (- n 1) (cons n acc))))
(list
  (all? number? (make-n 500 '()))
  (all? number? (append (make-n 200 '()) '("nope")))
  ((lambda () (and)))
  ((lambda () (or))))
"#;
    let (_, val) = run_source_captured(src).unwrap();
    assert_eq!(val, "(#t #f #t #f)");
}
