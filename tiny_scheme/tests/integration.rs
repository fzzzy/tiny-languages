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
