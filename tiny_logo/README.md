# tiny_logo

UCBLogo-inspired Logo turtle graphics compiler parsed with [`arbeto`](https://github.com/forest-rs/interloko), compiled directly to verified [`execution_tape`](https://github.com/forest-rs/execution) bytecode with native 64-bit floating-point arithmetic/trig and **proper self-tail-call optimization (`O(1)` stack)**, and rendered to standalone anti-aliased **PNG** or **SVG** images with zero extra rendering dependencies.

## Features

- `TO ... :params ... END` recursive procedures (compiled to native `execution_tape` functions with self-tail-recursion compiled into `O(1)`-stack loops)
- `REPEAT` / `REPCOUNT`, `IF`, `IFELSE`, `MAKE "var expr`, `STOP`, `OUTPUT`, `PRINT` / `SHOW`
- Turtle graphics: `FD`/`FORWARD`, `BK`/`BACK`, `RT`/`RIGHT`, `LT`/`LEFT`, `PU`/`PENUP`, `PD`/`PENDOWN`, `HOME`, `CS`/`CLEARSCREEN`, `CLEAN`, `HT`/`HIDETURTLE`, `ST`/`SHOWTURTLE`, `SETXY`/`SETPOS`, `SETX`, `SETY`, `SETH`/`SETHEADING`, `ARC`
- Pen styling: `SETPENCOLOR`/`SETPC` (16-color UCBLogo palette index, `"name`, or `[r g b]`), `SETPENSIZE`/`SETWIDTH`
- Native `f64` reporters & math: `XCOR`, `YCOR`, `HEADING`, `SIN`, `COS` (degrees), `SQRT`, `ABS`, `INT`, `ROUND`, `RANDOM`, `MINUS`

## Running

```sh
cargo run -p tiny_logo -- tiny_logo/examples/spirograph.logo /tmp/spirograph.png
cargo run -p tiny_logo -- tiny_logo/examples/koch.logo       /tmp/koch.svg
cargo run -p tiny_logo -- tiny_logo/examples/tree.logo       /tmp/tree.png --width 1024 --height 1024
cargo run -p tiny_logo -- tiny_logo/examples/polyspi.logo    /tmp/polyspi.png
cargo test -p tiny_logo
```

## Reference Documents & Sources

Local copies live in [`docs/`](docs/):

- **Brian Harvey, *Berkeley Logo (UCBLogo) Reference Manual***
  - Local copies: [`docs/ucblogo_manual.pdf`](docs/ucblogo_manual.pdf), [`docs/ucblogo_usermanual.txt`](docs/ucblogo_usermanual.txt), [`docs/ucblogo.texi`](docs/ucblogo.texi)
  - Online sources: [ucblogo.pdf (UC Berkeley)](https://people.eecs.berkeley.edu/~bh/downloads/ucblogo.pdf) · [`usermanual` (ucblogo-code)](https://raw.githubusercontent.com/jrincayc/ucblogo-code/master/usermanual) · [`docs/ucblogo.texi`](https://raw.githubusercontent.com/jrincayc/ucblogo-code/master/docs/ucblogo.texi)
- **Brian Harvey, *UCBLogo Evaluator & Tail-Call Design Notes***
  - Local copy: [`docs/ucblogo_evaluator.pdf`](docs/ucblogo_evaluator.pdf)
  - Online source: [`evaluator.pdf` (ucblogo-code)](https://raw.githubusercontent.com/jrincayc/ucblogo-code/master/evaluator.pdf)
- **Brian Harvey, *Computer Science Logo Style* (MIT Press / UC Berkeley)**
  - Local sample programs: [`docs/csls_plot.logo`](docs/csls_plot.logo), [`docs/csls_algs.logo`](docs/csls_algs.logo)
  - Online book & source: [CSLS Vol. 1 Table of Contents (UC Berkeley)](https://people.eecs.berkeley.edu/~bh/v1-toc2.html) · [`csls/plot`](https://raw.githubusercontent.com/jrincayc/ucblogo-code/master/csls/plot) · [`csls/algs`](https://raw.githubusercontent.com/jrincayc/ucblogo-code/master/csls/algs)
- **UCBLogo Official Unit Test Suites**
  - Local copies: [`docs/UnitTests-Turtle.lg`](docs/UnitTests-Turtle.lg), [`docs/UnitTests-Arithmetic.lg`](docs/UnitTests-Arithmetic.lg), [`docs/UnitTests-Control.lg`](docs/UnitTests-Control.lg)
  - Online source: [`jrincayc/ucblogo-code` `tests/`](https://github.com/jrincayc/ucblogo-code) ([`UnitTests-Turtle.lg`](https://raw.githubusercontent.com/jrincayc/ucblogo-code/master/tests/UnitTests-Turtle.lg), [`UnitTests-Arithmetic.lg`](https://raw.githubusercontent.com/jrincayc/ucblogo-code/master/tests/UnitTests-Arithmetic.lg), [`UnitTests-Control.lg`](https://raw.githubusercontent.com/jrincayc/ucblogo-code/master/tests/UnitTests-Control.lg))
