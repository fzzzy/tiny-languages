# tiny_forth

Forth-2012 Core subset (64-bit cells, colon definitions compiled to native `execution_tape` functions, `RECURSE`, `IF`/`ELSE`/`THEN`, `BEGIN`/`UNTIL`/`WHILE`/`REPEAT`/`AGAIN`, `DO`/`LOOP`/`+LOOP`/`I`/`J`/`LEAVE`, return stack, `VARIABLE`/`CONSTANT`, linear byte/cell memory, strings, and an `ok` REPL), parsed with [`arbeto`](https://github.com/forest-rs/interloko) and compiled directly to verified [`execution_tape`](https://github.com/forest-rs/execution) bytecode.

Passes all **538** assertions of the Forth-2012 Core test suite (`core.fr`).

## Running

```sh
cargo run -p tiny_forth -- tiny_forth/examples/fibonacci.fs
cargo run -p tiny_forth                                     # interactive `ok` REPL
cargo test -p tiny_forth
```

## Reference Documents & Conformance Suite

Local copies live in [`docs/`](docs/) and [`tests/forth2012/`](tests/forth2012/):

- **Forth 2012 Standard (Draft / Release Specification)**
  - Local copy: [`docs/forth-2012.pdf`](docs/forth-2012.pdf)
  - Online source: [Forth 2012 Standard PDF (forth-standard.org)](https://forth-standard.org/standard/forth2012.pdf) · [Core Word Set](https://forth-standard.org/standard/core)
- **Leo Brodie, *Starting FORTH***
  - Local copy: [`docs/Starting-FORTH.pdf`](docs/Starting-FORTH.pdf)
  - Online source: [Starting FORTH (FORTH, Inc.)](https://www.forth.com/starting-forth/) · [Direct PDF](https://www.forth.com/wp-content/uploads/2018/01/Starting-FORTH.pdf)
- **Richard W.M. Jones, *JONESFORTH***
  - Local copies: [`docs/jonesforth.S`](docs/jonesforth.S), [`docs/jonesforth.f`](docs/jonesforth.f)
  - Online source: [`jonesforth.S`](https://raw.githubusercontent.com/nornagon/jonesforth/master/jonesforth.S) · [`jonesforth.f`](https://raw.githubusercontent.com/nornagon/jonesforth/master/jonesforth.f)
- **Gerry Jackson, Forth 2012 Conformance Test Suite**
  - Local copies: [`tests/forth2012/core.fr`](tests/forth2012/core.fr), [`tests/forth2012/prelimtest.fth`](tests/forth2012/prelimtest.fth)
  - Online source: [`gerryjackson/forth2012-test-suite`](https://github.com/gerryjackson/forth2012-test-suite)
