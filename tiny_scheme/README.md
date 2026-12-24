# tiny_scheme

R7RS-small Scheme subset featuring true Lisp-1 lexical closures, `set!`, **proper tail calls** via native VM instructions (`O(1)` stack depth), variadic `lambda`, `apply`, `let`/`let*`/`letrec`/named `let`, `quasiquote`/`,`/`,@`, vectors, strings, exact integers & floats, and an interactive REPL — parsed with [`arbeto`](https://github.com/forest-rs/interloko) and compiled directly to verified [`execution_tape`](https://github.com/forest-rs/execution) bytecode.

Passes **272** conformance assertions from Alex Shinn's Chibi-Scheme `r7rs-tests.scm`.

## Running

```sh
cargo run -p tiny_scheme -- tiny_scheme/examples/sicp_demo.scm
cargo run -p tiny_scheme                                      # interactive REPL
cargo test -p tiny_scheme
```

## Reference Documents & Conformance Suite

Local copies live in [`docs/`](docs/) and [`tests/r7rs/`](tests/r7rs/):

- **Revised^7 Report on the Algorithmic Language Scheme (R7RS-small, 2013)**
  - Local copy: [`docs/r7rs.pdf`](docs/r7rs.pdf)
  - Online source: [r7rs.pdf (small.r7rs.org)](https://small.r7rs.org/attachment/r7rs.pdf)
- **Chibi-Scheme R7RS Conformance Test Suite**
  - Local copy: [`tests/r7rs/r7rs-tests.scm`](tests/r7rs/r7rs-tests.scm)
  - Online source: [`ashinn/chibi-scheme` `tests/r7rs-tests.scm`](https://raw.githubusercontent.com/ashinn/chibi-scheme/master/tests/r7rs-tests.scm)
