; John McCarthy, "Recursive Functions of Symbolic Expressions" (1960), Section 3e:
; Symbolic differentiation `DIFF[y; x]` using `MAPLIST` + algebraic simplification!

(DEFUN MAPLIST (L FN)
  (COND ((NULL L) NIL)
        (T (CONS (FN L) (MAPLIST (CDR L) FN)))))

(DEFUN MAPCAR (FN L)
  (COND ((NULL L) NIL)
        (T (CONS (FN (CAR L)) (MAPCAR FN (CDR L))))))

; McCarthy's raw DIFF[y; x] for PLUS and TIMES sums/products
(DEFUN DIFF (Y X)
  (COND ((ATOM Y) (COND ((EQ Y X) 1) (T 0)))
        ((EQ (CAR Y) 'PLUS)
         (CONS 'PLUS (MAPCAR (LAMBDA (E) (DIFF E X)) (CDR Y))))
        ((EQ (CAR Y) 'TIMES)
         (LIST 'PLUS
               (LIST 'TIMES (CADR Y) (DIFF (CADDR Y) X))
               (LIST 'TIMES (DIFF (CADR Y) X) (CADDR Y))))
        (T 0)))

; Algebraic simplifier for PLUS and TIMES
(DEFUN SIMP (E)
  (COND ((ATOM E) E)
        ((EQ (CAR E) 'PLUS)
         (SIMP-PLUS (SIMP (CADR E)) (SIMP (CADDR E))))
        ((EQ (CAR E) 'TIMES)
         (SIMP-TIMES (SIMP (CADR E)) (SIMP (CADDR E))))
        (T E)))

(DEFUN SIMP-PLUS (A B)
  (COND ((EQ A 0) B)
        ((EQ B 0) A)
        ((AND (NUMBERP A) (NUMBERP B)) (PLUS A B))
        (T (LIST 'PLUS A B))))

(DEFUN SIMP-TIMES (A B)
  (COND ((OR (EQ A 0) (EQ B 0)) 0)
        ((EQ A 1) B)
        ((EQ B 1) A)
        ((AND (NUMBERP A) (NUMBERP B)) (TIMES A B))
        (T (LIST 'TIMES A B))))

; Differentiate d/dx (x*x + 3*x + 5) = (x + x) + 3
(PRINT (SIMP (DIFF '(PLUS (TIMES X X) (PLUS (TIMES 3 X) 5)) 'X)))

; Exercise MAPLIST (suffixes of a list) and constant product simplification (2*3 = 6)
(PRINT (MAPLIST '(A B C) (LAMBDA (S) (CAR S))))
(PRINT (SIMP '(TIMES 2 3)))
