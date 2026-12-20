; Classic functions from McCarthy (1960) & LISP 1.5 Programmer's Manual (1962)

; FF[x] — first atomic symbol of an S-expression (McCarthy 1960 §3c)
(DEFUN FF (X)
  (COND ((ATOM X) X)
        (T (FF (CAR X)))))

; SUBST[x; y; z] — substitute x for all occurrences of atom y in z
(DEFUN SUBST (X Y Z)
  (COND ((ATOM Z) (COND ((EQ Z Y) X) (T Z)))
        (T (CONS (SUBST X Y (CAR Z))
                 (SUBST X Y (CDR Z))))))

; FLATTEN — flatten nested S-expression tree to a list of atoms
(DEFUN FLATTEN (X)
  (COND ((NULL X) NIL)
        ((ATOM X) (LIST X))
        (T (APPEND (FLATTEN (CAR X)) (FLATTEN (CDR X))))))

; FILTER + QUICKSORT over integer lists (showing lexical closures passed to FILTER!)
(DEFUN FILTER (PRED XS)
  (COND ((NULL XS) NIL)
        ((PRED (CAR XS)) (CONS (CAR XS) (FILTER PRED (CDR XS))))
        (T (FILTER PRED (CDR XS)))))

(DEFUN QSORT (XS)
  (COND ((NULL XS) NIL)
        (T (APPEND (QSORT (FILTER (LAMBDA (Y) (LESSP Y (CAR XS))) (CDR XS)))
                   (CONS (CAR XS)
                         (QSORT (FILTER (LAMBDA (Y) (NOT (LESSP Y (CAR XS)))) (CDR XS))))))))

(PRINT (FF '(((A . B) . C) . D)))
(PRINT (SUBST '(X . Y) 'B '(A (B C) B)))
(PRINT (FLATTEN '((1 (2 3)) (4 (5)))))
(PRINT (QSORT '(5 2 8 1 9 3 7 4 6)))
