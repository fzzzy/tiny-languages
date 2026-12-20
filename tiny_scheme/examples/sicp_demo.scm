; R7RS-small Scheme showcase on execution_tape

; Higher-order functions + variadic rest args
(define (map f xs)
  (if (null? xs)
      '()
      (cons (f (car xs)) (map f (cdr xs)))))

; Mutable lexical closure (SICP bank account!)
(define (make-counter start)
  (let ((n start))
    (lambda (step)
      (set! n (+ n step))
      n)))

; Proper tail-recursive loop via named `let` (runs in O(1) VM stack!)
(define (sum-to n)
  (let loop ((i 1) (acc 0))
    (if (> i n)
        acc
        (loop (+ i 1) (+ acc i)))))

(define c (make-counter 10))
(display "Squares: ")
(write (map (lambda (x) (* x x)) '(1 2 3 4 5)))
(newline)

(display "Counter: ")
(display (c 5)) (display " ") (display (c 7))
(newline)

(display "Sum 1..500: ")
(display (sum-to 500))
(newline)
