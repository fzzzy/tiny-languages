; John McCarthy's famous 1960 metacircular LISP evaluator (EVAL. / EVCON. / EVLIS.)
; running inside tiny_lisp compiled to execution_tape!

(DEFUN NULL. (X)
  (EQ X '()))

(DEFUN AND. (X Y)
  (COND (X (COND (Y 'T) ('T '())))
        ('T '())))

(DEFUN NOT. (X)
  (COND (X '())
        ('T 'T)))

(DEFUN APPEND. (X Y)
  (COND ((NULL. X) Y)
        ('T (CONS (CAR X) (APPEND. (CDR X) Y)))))

(DEFUN PAIR. (X Y)
  (COND ((AND. (NULL. X) (NULL. Y)) '())
        ((AND. (NOT. (ATOM X)) (NOT. (ATOM Y)))
         (CONS (LIST (CAR X) (CAR Y))
               (PAIR. (CDR X) (CDR Y))))))

(DEFUN ASSOC. (X Y)
  (COND ((EQ (CAAR Y) X) (CADAR Y))
        ('T (ASSOC. X (CDR Y)))))

(DEFUN EVAL. (E A)
  (COND
    ((ATOM E) (ASSOC. E A))
    ((ATOM (CAR E))
     (COND
       ((EQ (CAR E) 'QUOTE) (CADR E))
       ((EQ (CAR E) 'ATOM)  (ATOM   (EVAL. (CADR E) A)))
       ((EQ (CAR E) 'EQ)    (EQ     (EVAL. (CADR E) A) (EVAL. (CADDR E) A)))
       ((EQ (CAR E) 'CAR)   (CAR    (EVAL. (CADR E) A)))
       ((EQ (CAR E) 'CDR)   (CDR    (EVAL. (CADR E) A)))
       ((EQ (CAR E) 'CONS)  (CONS   (EVAL. (CADR E) A) (EVAL. (CADDR E) A)))
       ((EQ (CAR E) 'COND)  (EVCON. (CDR E) A))
       ('T (EVAL. (CONS (ASSOC. (CAR E) A) (CDR E)) A))))
    ((EQ (CAAR E) 'LABEL)
     (EVAL. (CONS (CADDAR E) (CDR E))
            (CONS (LIST (CADAR E) (CAR E)) A)))
    ((EQ (CAAR E) 'LAMBDA)
     (EVAL. (CADDAR E)
            (APPEND. (PAIR. (CADAR E) (EVLIS. (CDR E) A)) A)))))

(DEFUN EVCON. (C A)
  (COND ((EVAL. (CAAR C) A) (EVAL. (CADAR C) A))
        ('T (EVCON. (CDR C) A))))

(DEFUN EVLIS. (M A)
  (COND ((NULL. M) '())
        ('T (CONS (EVAL. (CAR M) A) (EVLIS. (CDR M) A)))))

; Run a recursive SUBST inside McCarthy's metacircular EVAL.!
(PRINT
  (EVAL.
    '((LABEL SUBST (LAMBDA (X Y Z)
                     (COND ((ATOM Z) (COND ((EQ Z Y) X) ('T Z)))
                           ('T (CONS (SUBST X Y (CAR Z))
                                     (SUBST X Y (CDR Z)))))))
      'M 'B '(A B (A B C) D))
    '()))
