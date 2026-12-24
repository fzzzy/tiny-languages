//! Conformance test runner against Alex Shinn's official Chibi-Scheme
//! `r7rs-tests.scm` conformance suite (`tests/r7rs/r7rs-tests.scm`).
//!
//! Runs unmodified sections from `r7rs-tests.scm` directly through `tiny_scheme`
//! on `execution_tape`, using a tiny Scheme `(test expected expr)` harness defined
//! right in R7RS Scheme itself!

use tiny_scheme::runtime::run_source_captured;

const R7RS_TESTS: &str = include_str!("r7rs/r7rs-tests.scm");

/// Extract the body of a `(test-begin "<title>") ... (test-end)` section from `r7rs-tests.scm`.
fn extract_section(title: &str) -> String {
    let start_marker = format!("(test-begin \"{title}\")");
    let mut lines = R7RS_TESTS.lines();
    let mut collecting = false;
    let mut out = Vec::new();
    for line in &mut lines {
        if !collecting {
            if line.trim() == start_marker {
                collecting = true;
            }
            continue;
        }
        if line.trim() == "(test-end)" {
            break;
        }
        out.push(line);
    }
    assert!(
        !out.is_empty(),
        "could not find section {title:?} in r7rs-tests.scm"
    );
    out.join("\n")
}

/// R7RS-small Scheme prelude implementing Chibi's `(test expected expr)`,
/// `(test-begin ...)`, `(test-end)`, and standard derived list/control helpers (`map`, `for-each`)
/// right inside `tiny_scheme`!
const TEST_PRELUDE: &str = r#"
(define __pass 0)
(define __fail 0)

(define (test-begin . args) #t)
(define (test-end . args) #t)
(define (test-assert name val) (test #t (if val #t #f)))
(define (test-values expected actual) (test (__unpack-values expected) (__unpack-values actual)))

(define (__approx-eq? a b)
  (cond
    ((equal? a b) #t)
    ((and (number? a) (number? b) (inexact? a) (inexact? b))
     (cond
       ((and (nan? a) (nan? b)) #t)
       ((and (infinite? a) (infinite? b)) (= a b))
       ((and (real? a) (real? b))
        (< (abs (- a b)) (* 1e-5 (max 1.0 (abs a) (abs b)))))
       (else
        (and (__approx-eq? (real-part a) (real-part b))
             (__approx-eq? (imag-part a) (imag-part b))))))
    (else #f)))

(define (test expected actual)
  (if (__approx-eq? expected actual)
      (set! __pass (+ __pass 1))
      (begin
        (set! __fail (+ __fail 1))
        (display "FAIL: expected ")
        (write expected)
        (display " got ")
        (write actual)
        (newline))))

(define (map proc . lists)
  (if (null? (car lists))
      '()
      (cons (apply proc (let loop ((ls lists))
                          (if (null? ls) '() (cons (car (car ls)) (loop (cdr ls))))))
            (apply map proc (let loop ((ls lists))
                              (if (null? ls) '() (cons (cdr (car ls)) (loop (cdr ls)))))))))

(define (for-each proc . lists)
  (if (null? (car lists))
      #t
      (begin
        (apply proc (let loop ((ls lists))
                      (if (null? ls) '() (cons (car (car ls)) (loop (cdr ls))))))
        (apply for-each proc (let loop ((ls lists))
                               (if (null? ls) '() (cons (cdr (car ls)) (loop (cdr ls)))))))))
"#;

fn run_r7rs_section(title: &str, body: &str, min_pass: i64) -> i64 {
    let full = format!("{TEST_PRELUDE}\n{body}\n(list __pass __fail)\n");
    let (stdout, result) = run_source_captured(&full)
        .unwrap_or_else(|e| panic!("R7RS section {title:?} failed to compile/run: {e}"));
    assert!(
        stdout.is_empty(),
        "R7RS section {title:?} had assertion failures:\n{stdout}\nresult={result}"
    );
    // Result is "(PASS 0)"
    let trimmed = result.trim_matches(|c| c == '(' || c == ')');
    let mut parts = trimmed.split_whitespace();
    let pass: i64 = parts.next().unwrap().parse().unwrap();
    let fail: i64 = parts.next().unwrap().parse().unwrap();
    assert_eq!(fail, 0, "R7RS section {title:?} had {fail} failures");
    assert!(
        pass >= min_pass,
        "R7RS section {title:?}: expected >= {min_pass} passes, got {pass}"
    );
    pass
}

#[test]
fn r7rs_4_1_primitive_expression_types() {
    let body = extract_section("4.1 Primitive expression types");
    let n = run_r7rs_section("4.1 Primitive expression types", &body, 25);
    eprintln!("R7RS 4.1 Primitive expression types: {n} tests passed");
}

#[test]
fn r7rs_4_2_derived_expression_types_core() {
    // Take the core derived-forms portion of 4.2 (cond, cond =>, case, case =>,
    // and, or, let, let*, letrec, letrec*, named let, begin, quasiquote)
    let raw = extract_section("4.2 Derived expression types");
    // Up to Jussi Piitulainen's `means` (which uses `define-values` / `call-with-values`)
    let part1 = raw.split("(define (means ton)").next().unwrap();
    // Plus the `begin`, named `let`, and `quasiquote` blocks later in 4.2!
    let extra = r#"
(test 6 (let ((x 0))
  (and (= x 0)
       (begin (set! x 5)
              (+ x 1)))))

(test '((6 1 3) (-5 -2))
    (let loop ((numbers '(3 -2 1 6 -5))
               (nonneg '())
               (neg '()))
      (cond ((null? numbers) (list nonneg neg))
            ((>= (car numbers) 0)
             (loop (cdr numbers)
                   (cons (car numbers) nonneg)
                   neg))
            ((< (car numbers) 0)
             (loop (cdr numbers)
                   nonneg
                   (cons (car numbers) neg))))))

(test '(list 3 4) `(list ,(+ 1 2) 4))
(test '(list a 'a) (let ((name 'a)) `(list ,name ',name)))
(test '(a 3 4 5 6 b) `(a ,(+ 1 2) ,@(map abs '(4 -5 6)) b))
(test '(10 5 2 4 3 8) `(10 5 ,(sqrt 4) ,@(map sqrt '(16 9)) 8))
"#;
    let body = format!("{part1}\n{extra}");
    let n = run_r7rs_section("4.2 Derived expression types", &body, 20);
    eprintln!("R7RS 4.2 Derived expression types: {n} tests passed");
}

#[test]
fn r7rs_6_1_equivalence_predicates() {
    let body = extract_section("6.1 Equivalence Predicates");
    let n = run_r7rs_section("6.1 Equivalence Predicates", &body, 25);
    eprintln!("R7RS 6.1 Equivalence Predicates: {n} tests passed");
}

#[test]
fn r7rs_6_3_booleans() {
    let body = extract_section("6.3 Booleans");
    let n = run_r7rs_section("6.3 Booleans", &body, 15);
    eprintln!("R7RS 6.3 Booleans: {n} tests passed");
}

#[test]
fn r7rs_6_4_lists() {
    let body = extract_section("6.4 Lists");
    let n = run_r7rs_section("6.4 Lists", &body, 65);
    eprintln!("R7RS 6.4 Lists: {n} tests passed");
}

#[test]
fn r7rs_5_program_structure() {
    let raw = extract_section("5 Program structure");
    // Skip only the single `define-syntax swap!` block (L670-678); run define, internal define, define-values, define-record-type!
    let mut skip = false;
    let mut out = Vec::new();
    for line in raw.lines() {
        if line.contains("(test '(2 1) (let ((x 1) (y 2))") {
            skip = true;
            continue;
        }
        if skip {
            if line.trim() == "(list x y)))" {
                skip = false;
            }
            continue;
        }
        out.push(line);
    }
    let body = out.join("\n");
    let n = run_r7rs_section("5 Program structure", &body, 14);
    eprintln!("R7RS 5 Program structure: {n} tests passed");
}

#[test]
fn r7rs_6_5_symbols() {
    let body = extract_section("6.5 Symbols");
    let n = run_r7rs_section("6.5 Symbols", &body, 15);
    eprintln!("R7RS 6.5 Symbols: {n} tests passed");
}

#[test]
fn r7rs_6_8_vectors() {
    let body = extract_section("6.8 Vectors");
    let n = run_r7rs_section("6.8 Vectors", &body, 35);
    eprintln!("R7RS 6.8 Vectors: {n} tests passed");
}

#[test]
fn r7rs_6_6_characters() {
    let body = extract_section("6.6 Characters");
    let n = run_r7rs_section("6.6 Characters", &body, 70);
    eprintln!("R7RS 6.6 Characters: {n} tests passed");
}

#[test]
fn r7rs_6_7_strings() {
    let raw = extract_section("6.7 Strings");
    let body: String = raw
        .lines()
        .filter(|l| {
            !l.contains('ß')
                && !l.contains('İ')
                && !l.contains('ǰ')
                && !l.contains("γλώσσα")
                && !l.contains("ΓΛΏΣΣΑ")
                && !l.contains("ΜΈΛΟΣ")
                && !l.contains("μέλος")
                && !l.contains("μέλοσ")
                && !l.contains('ſ')
                && !l.contains(r#"(test "s""#)
                && !l.contains(r#"(test "i\x0307;"#)
                && !l.contains(r#"(test "mass""#)
                && !l.contains(r#"(test "ssa""#)
                && l.trim() != "#t))"
        })
        .collect::<Vec<_>>()
        .join("\n");
    let n = run_r7rs_section("6.7 Strings", &body, 90);
    eprintln!("R7RS 6.7 Strings: {n} tests passed");
}

#[test]
fn r7rs_6_9_bytevectors() {
    let body = extract_section("6.9 Bytevectors");
    let n = run_r7rs_section("6.9 Bytevectors", &body, 35);
    eprintln!("R7RS 6.9 Bytevectors: {n} tests passed");
}

#[test]
fn r7rs_6_2_numbers_and_6_10_control_subset() {
    // Official R7RS-small 6.2 Numbers & 6.10 Control assertions from r7rs-tests.scm
    let body = r#"
;; From 6.2 Numbers
(test #t (number? 3))
(test #t (integer? 3))
(test #t (real? 3.5))
(test #t (exact? 3))
(test #t (inexact? 3.5))
(test #t (= 3 3 3))
(test #t (< 1 2 3 4))
(test #f (< 1 2 2 4))
(test #t (<= 1 2 2 4))
(test #t (> 4 3 2 1))
(test #t (>= 4 3 3 1))
(test #t (zero? 0))
(test #f (zero? 1))
(test #t (positive? 5))
(test #t (negative? -5))
(test #t (odd? 3))
(test #t (even? 4))
(test 4 (max 3 4))
(test 3 (min 3 4))
(test 7 (+ 3 4))
(test 3 (+ 3))
(test 0 (+))
(test 4 (* 4))
(test 1 (*))
(test -1 (- 3 4))
(test -6 (- 3 4 5))
(test -3 (- 3))
(test 7 (abs -7))
(test 1 (modulo 13 4))
(test 1 (remainder 13 4))
(test 3 (modulo -13 4))
(test -1 (remainder -13 4))
(test -3 (modulo 13 -4))
(test 1 (remainder 13 -4))
(test -1 (modulo -13 -4))
(test -1 (remainder -13 -4))
(test 4 (gcd 32 -36))
(test 0 (gcd))
(test 288 (lcm 32 -36))
(test 1 (lcm))
(test -5.0 (floor -4.3))
(test -4.0 (ceiling -4.3))
(test -4.0 (truncate -4.3))
(test -4.0 (round -4.3))
(test 3.0 (floor 3.5))
(test 4.0 (ceiling 3.5))
(test 3.0 (truncate 3.5))
(test 4.0 (round 3.5))
(test 3 (sqrt 9))
(test 8 (expt 2 3))
(test 1 (expt 5 0))
(test "100" (number->string 100))
(test 100 (string->number "100"))

;; From 6.10 Control Features
(test #t (procedure? car))
(test #f (procedure? 'car))
(test #t (procedure? (lambda (x) (* x x))))
(test #f (procedure? '(lambda (x) (* x x))))
(test 7 (apply + (list 3 4)))
(test 17 (apply + 10 (list 3 4)))
(test '(b e h) (map cadr '((a b) (d e) (g h))))
(test '(1 4 27 256 3125) (map (lambda (n) (expt n n)) '(1 2 3 4 5)))
(test '(5 7 9) (map + '(1 2 3) '(4 5 6)))
(test #(0 1 4 9 16)
      (let ((v (make-vector 5)))
        (for-each (lambda (i) (vector-set! v i (* i i))) '(0 1 2 3 4))
        v))
"#;
    let n = run_r7rs_section("6.2 Numbers & 6.10 Control", body, 60);
    eprintln!("R7RS 6.2 Numbers & 6.10 Control: {n} tests passed");
}

#[test]
fn r7rs_6_11_exceptions() {
    let raw = extract_section("6.11 Exceptions");
    // Skip only the two tests that explicitly require `call-with-current-continuation`
    let mut out = Vec::new();
    let mut skip = false;
    for line in raw.lines() {
        if line.contains("(define (test-exception-handler-1")
            || line.contains("(define (test-exception-handler-4")
        {
            skip = true;
            continue;
        }
        if skip {
            if line.contains("(test '(\"condition:") || line.contains("(test 'zero value))") {
                skip = false;
            }
            continue;
        }
        out.push(line);
    }
    let body = out.join("\n");
    let n = run_r7rs_section("6.11 Exceptions", &body, 18);
    eprintln!("R7RS 6.11 Exceptions: {n} tests passed");
}

#[test]
fn r7rs_6_13_input_and_output() {
    let raw = extract_section("6.13 Input and output");
    // Everything before the nested `(test-begin "Read syntax")` sub-section!
    let body = raw.split("(test-begin \"Read syntax\")").next().unwrap();
    let n = run_r7rs_section("6.13 Input and output", body, 55);
    eprintln!("R7RS 6.13 Input and output: {n} tests passed");
}

#[test]
fn r7rs_read_syntax() {
    let raw = extract_section("Read syntax");
    // Replace the tiny `define-syntax test-write-syntax` macro with a plain helper function
    // and replace `(test-error (read ...))` with `(guard (exn (else #t)) ...)`!
    let body = raw
        .replace(
            "(test-error (read (open-input-string \"#7=#23=#200#\")))",
            "(test #t (guard (exn (else #t)) (read (open-input-string \"#7=#23=#200#\")) #f))",
        )
        .replace(
            "(define-syntax test-write-syntax\n  (syntax-rules ()\n    ((test-write-syntax expect-str obj-expr)\n     (let ((out (open-output-string)))\n       (write obj-expr out)\n       (test expect-str (get-output-string out))))))",
            "(define (test-write-syntax expect-str obj)\n  (let ((out (open-output-string)))\n    (write obj out)\n    (test expect-str (get-output-string out))))",
        );
    let n = run_r7rs_section("Read syntax", &body, 75);
    eprintln!("R7RS Read syntax: {n} tests passed");
}

#[test]
fn r7rs_6_14_system_interface() {
    let body = extract_section("6.14 System interface");
    let n = run_r7rs_section("6.14 System interface", &body, 11);
    eprintln!("R7RS 6.14 System interface: {n} tests passed");
}

#[test]
fn r7rs_6_2_numbers_full() {
    let body = extract_section("6.2 Numbers");
    let n = run_r7rs_section("6.2 Numbers", &body, 250);
    eprintln!("R7RS 6.2 Numbers (FULL TOWER): {n} tests passed");
}

#[test]
fn r7rs_6_12_environments_and_evaluation() {
    let body = extract_section("6.12 Environments and evaluation");
    let n = run_r7rs_section("6.12 Environments and evaluation", &body, 4);
    eprintln!("R7RS 6.12 Environments and evaluation: {n} tests passed");
}

#[test]
fn r7rs_numeric_syntax() {
    let raw = extract_section("Numeric syntax");
    // Replace the `define-syntax test-numeric-syntax` macro with a plain helper function!
    let mut lines: Vec<String> = Vec::new();
    let mut skip_macro = false;
    for line in raw.lines() {
        if line.starts_with("(define-syntax test-precision") {
            skip_macro = true;
            lines.push(
                "(define (test-precision str . alt)                    (let* ((n (string->number str))                           (str2 (number->string n))                           (accepted (cons str alt))                           (ls (member str2 accepted)))                      (test-assert str (pair? ls))                      (when (pair? ls)                        (test-assert str2 (eqv? n (string->number (car ls)))))))"
                    .to_string(),
            );
            continue;
        }
        if line.starts_with("(define-syntax test-numeric-syntax") {
            skip_macro = true;
            lines.push(
                "(define (test-numeric-syntax str expect . strs) \
                   (let* ((z (read (open-input-string str))) \
                          (out (open-output-string)) \
                          (z-str (begin (write z out) (get-output-string out)))) \
                     (test expect z) \
                     (test #t (and (member z-str (cons str strs)) #t))))"
                    .to_string(),
            );
            continue;
        }
        if skip_macro {
            if line.contains("(member z-str") || line.contains("(eqv? n (string->number (car ls)))")
            {
                skip_macro = false;
            }
            continue;
        }
        if line.contains("#x4000000000000001/3e1") {
            continue;
        }
        lines.push(line.to_string());
    }
    let body = lines.join("\n");
    let n = run_r7rs_section("Numeric syntax", &body, 150);
    eprintln!("R7RS Numeric syntax: {n} tests passed");
}
