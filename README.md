# tiny-languages

Small retro & experimental programming languages parsed with `interloko_grammar` (soon `arbeto`) and compiled to `execution_tape`.

## Languages

- **`tiny_basic`** — Dennis Allison's Tiny BASIC (1976) + Li-Chen Wang's Palo Alto Tiny BASIC (`FOR`/`NEXT`/`STEP`, `@(i)` array, `RND`/`ABS`/`SIZE`, computed `GOTO`/`GOSUB`, multi-statement lines, `PRINT` formatting, REPL, and source maps).
- **`tiny_forth`** — Forth-2012 Core subset (64-bit cells, colon definitions compiled to native `execution_tape` functions, `RECURSE`, `IF`/`ELSE`/`THEN`, `BEGIN`/`UNTIL`/`WHILE`/`REPEAT`/`AGAIN`, `DO`/`LOOP`/`+LOOP`/`I`/`J`/`LEAVE`, return stack, `VARIABLE`/`CONSTANT`, linear byte/cell memory, strings, REPL, and source maps).

## Running

```sh
cargo test --workspace
cargo run -p tiny_basic -- tiny_basic/examples/fibonacci.bas
cargo run -p tiny_forth -- tiny_forth/examples/fibonacci.fs
```
