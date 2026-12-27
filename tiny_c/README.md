# tiny_c

ANSI C89 (X3.159-1989 / ISO C90) subset compiler and interactive REPL parsed with [`arbeto`](https://github.com/forest-rs/interloko) and compiled directly to verified [`execution_tape`](https://github.com/forest-rs/execution) bytecode with exact `SourceMap` spans.

## Features

- **Types & Declarations (C89 §3.5):** `void`, `char`, `signed`/`unsigned`, `short`, `int`, `long`, multi-level pointers (`*`), arrays (`int a[10]`, `int a[] = {...}`, `char s[] = "..."`), `struct` (with `.` and `->`), `enum`, `typedef`, and `sizeof`.
- **Expressions (C89 §3.3):** Full 15-level ANSI C precedence hierarchy — arithmetic, bitwise (`&`, `|`, `^`, `~`, `<<`, `>>`), comparisons, short-circuit `&&` / `||`, ternary `?:`, comma operator, compound assignments (`+=`, `-=`, `*=`, `/=`, `%=`, `<<=`, `>>=`, `&=`, `^=`, `|=`), prefix/postfix `++`/`--`, casts, and scaled pointer arithmetic.
- **Control Flow (C89 §3.6):** `if`/`else`, `while`, `do ... while`, `for`, `switch`/`case`/`default` (with standard C fall-through), `break`, `continue`, and `return`.
- **Functions & Runtime:** Every C function compiles to a native `execution_tape` `FuncId` with its own linear stack frame; built-in `<stdio.h>`, `<stdlib.h>`, and `<string.h>` host functions (`printf`, `puts`, `putchar`, `getchar`, `malloc`, `calloc`, `free`, `memcpy`, `memset`, `strlen`, `strcmp`, `strcpy`, `abs`, `exit`).

## Running

```sh
cargo run -p tiny_c -- tiny_c/examples/fibonacci.c
cargo run -p tiny_c -- tiny_c/examples/quicksort.c
cargo run -p tiny_c -- --disasm tiny_c/examples/fibonacci.c
cargo run -p tiny_c                                      # interactive c89> REPL
cargo test -p tiny_c
```

## Reference Documents

Local copies live in [`docs/`](docs/):

- **ANSI C89 Final Draft Standard (X3J11 / ISO C90)**
  - Local copies: [`docs/c89-draft.txt`](docs/c89-draft.txt), [`docs/c89-draft.html`](docs/c89-draft.html)
  - Online source: [port70.net C89 Draft](https://port70.net/~nsz/c/c89/c89-draft.html)
