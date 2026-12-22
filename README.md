# tiny-languages

Five classic tiny programming languages parsed with `arbeto` and compiled directly to verified `execution_tape` bytecode with `SourceMap` spans and interactive REPLs.

## Languages

- **`tiny_basic`** — Dennis Allison's Tiny BASIC (1976) + Li-Chen Wang's Palo Alto Tiny BASIC (`FOR`/`NEXT`/`STEP`, `@(i)` array, `RND`/`ABS`/`SIZE`, computed `GOTO`/`GOSUB`, multi-statement lines, `PRINT` formatting, REPL). Reference PDFs in `tiny_basic/docs/`.
- **`tiny_forth`** — Forth-2012 Core subset (64-bit cells, colon definitions compiled to native `execution_tape` functions, `RECURSE`, `IF`/`ELSE`/`THEN`, `BEGIN`/`UNTIL`/`WHILE`/`REPEAT`/`AGAIN`, `DO`/`LOOP`/`+LOOP`/`I`/`J`/`LEAVE`, return stack, `VARIABLE`/`CONSTANT`, linear byte/cell memory, strings, `ok` REPL). Reference PDFs in `tiny_forth/docs/`.
- **`tiny_lisp`** — McCarthy LISP 1.5 (1960 / 1962) with the 7 primitives, `LAMBDA`, `LABEL` self-recursion, `DEFUN`/`DEFINE`, `COND`, dotted pairs, and McCarthy's 1960 metacircular `EVAL.` running in `tiny_lisp/examples/metacircular.lisp`. Reference PDFs in `tiny_lisp/docs/`.
- **`tiny_scheme`** — R7RS-small Scheme subset (true Lisp-1 lexical closures, `set!`, **proper tail calls** via trampoline, variadic `lambda`, `apply`, `let`/`let*`/`letrec`/named `let`, `quasiquote`/`,`/`,@`, vectors, strings, floats/ints, REPL). Official R7RS-small PDF in `tiny_scheme/docs/r7rs.pdf`.
- **`tiny_logo`** — UCBLogo-inspired Logo turtle graphics (`TO`/`END` recursive procedures, `REPEAT`/`REPCOUNT`, `IF`/`IFELSE`, `MAKE`, `FD`/`BK`/`RT`/`LT`/`PU`/`PD`/`SETXY`/`ARC`/`SETPENCOLOR`/`SETPENSIZE`, native `f64` trig & math on `execution_tape`, rendering standalone `.png` & `.svg` images).

## Running

```sh
cargo test --workspace
cargo run -p tiny_basic  -- tiny_basic/examples/fibonacci.bas
cargo run -p tiny_forth  -- tiny_forth/examples/fibonacci.fs
cargo run -p tiny_lisp   -- tiny_lisp/examples/metacircular.lisp
cargo run -p tiny_scheme -- tiny_scheme/examples/sicp_demo.scm
cargo run -p tiny_logo   -- tiny_logo/examples/spirograph.logo /tmp/spirograph.png
```
