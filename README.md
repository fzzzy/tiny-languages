# tiny-languages

Small retro & experimental programming languages parsed with `interloko_grammar` (soon `arbeto`) and compiled to `execution_tape`.

## Languages

- **`tiny_basic`** — Dennis Allison's Tiny BASIC (PCC 1975 / DDJ Vol. 1 No. 1 1976), compiled to `execution_tape` with REPL and source maps.

## Running

```sh
cargo test --workspace
cargo run -p tiny_basic -- tiny_basic/examples/fibonacci.bas
```
