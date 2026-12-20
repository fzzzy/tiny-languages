\ Classic Forth-2012 Fibonacci & Factorial demo

: FIB ( n -- fib[n] )
  DUP 2 < IF EXIT THEN
  0 1 ROT 1 DO
    SWAP OVER +
  LOOP
  NIP ;

: FACT ( n -- n! )
  DUP 2 < IF DROP 1 EXIT THEN
  DUP 1- RECURSE * ;

." Fibonacci 0..10:" CR
11 0 DO
  I FIB .
LOOP
CR

." 10! = " 10 FACT . CR
