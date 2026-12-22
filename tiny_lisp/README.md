# tiny_lisp

McCarthy LISP 1.5 (1960 / 1962) with the 7 primitives (`QUOTE`, `ATOM`, `EQ`, `CAR`, `CDR`, `CONS`, `COND`), `LAMBDA`, `LABEL` self-recursion, `DEFUN`/`DEFINE`, dotted pairs, and McCarthy's 1960 metacircular `EVAL.` running natively in [`examples/metacircular.lisp`](examples/metacircular.lisp), parsed with [`arbeto`](https://github.com/forest-rs/interloko) and compiled directly to verified [`execution_tape`](https://github.com/forest-rs/execution) bytecode.

## Running

```sh
cargo run -p tiny_lisp -- tiny_lisp/examples/metacircular.lisp
cargo run -p tiny_lisp -- tiny_lisp/examples/wang_prover.lisp
cargo run -p tiny_lisp -- tiny_lisp/examples/diff.lisp
cargo run -p tiny_lisp                                         # interactive REPL
cargo test -p tiny_lisp
```

## Reference Documents & Sources

Local copies live in [`docs/`](docs/):

- **John McCarthy, "Recursive Functions of Symbolic Expressions and Their Computation by Machine, Part I" (*Communications of the ACM*, April 1960)**
  - Local copy: [`docs/McCarthy_1960_Recursive_Functions.pdf`](docs/McCarthy_1960_Recursive_Functions.pdf)
  - Online source: [recursive.pdf (Stanford Formal Reasoning Group)](https://www-formal.stanford.edu/jmc/recursive.pdf)
- **John McCarthy, Paul W. Abrahams, Daniel J. Edwards, Timothy P. Hart, and Michael I. Levin, *LISP 1.5 Programmer's Manual* (MIT Press, 1962)**
  - Local copy: [`docs/LISP_1.5_Programmers_Manual_1962.pdf`](docs/LISP_1.5_Programmers_Manual_1962.pdf)
  - Online source: [LISP 1.5 Programmer's Manual PDF (Software Preservation Group)](https://www.softwarepreservation.org/projects/LISP/book/LISP%201.5%20Programmers%20Manual.pdf)
