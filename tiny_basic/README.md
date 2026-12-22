# tiny_basic

Dennis Allison's Tiny BASIC (1976) with Li-Chen Wang's Palo Alto Tiny BASIC extensions (`FOR`/`NEXT`/`STEP`, `@(i)` array, `RND`/`ABS`/`SIZE`, computed `GOTO`/`GOSUB`, multi-statement lines, `PRINT` width formatting, and an interactive REPL), parsed with [`arbeto`](https://github.com/forest-rs/interloko) and compiled directly to verified [`execution_tape`](https://github.com/forest-rs/execution) bytecode.

## Running

```sh
cargo run -p tiny_basic -- tiny_basic/examples/fibonacci.bas
cargo run -p tiny_basic                                      # interactive REPL
cargo test -p tiny_basic
```

## Reference Documents & Sources

Local copies live in [`docs/`](docs/) and [`examples/patb/`](examples/patb/):

- **Dr. Dobb's Journal, Vol. 1, No. 1 (January 1976) — Dennis Allison, "Design Notes for Tiny BASIC"**
  - Local copy: [`docs/DDJ_Vol1_No1_1976-01_Allison_Tiny_BASIC.pdf`](docs/DDJ_Vol1_No1_1976-01_Allison_Tiny_BASIC.pdf)
  - Online archive: [Dr. Dobb's Journal Vol. 1 (Internet Archive)](https://archive.org/details/dr_dobbs_journal_vol_01) · [HTML transcription at ittybittycomputers.com](http://www.ittybittycomputers.com/IttyBitty/TinyBasic/DDJ1/Design.html)
- **Dr. Dobb's Journal, Vol. 1, No. 5 (May 1976) — Li-Chen Wang, "Palo Alto Tiny BASIC"**
  - Local copy: [`docs/DDJ_Vol1_No5_1976-05_Wang_Palo_Alto_Tiny_BASIC.pdf`](docs/DDJ_Vol1_No5_1976-05_Wang_Palo_Alto_Tiny_BASIC.pdf)
  - Online archive: [Dr. Dobb's Journal Vol. 1 (Internet Archive)](https://archive.org/details/dr_dobbs_journal_vol_01)
- **Tom Pittman, *Tiny BASIC User Manual* (1976)**
  - Local copy: [`docs/Pittman_Tiny_BASIC_User_Manual_1976.pdf`](docs/Pittman_Tiny_BASIC_User_Manual_1976.pdf)
  - Online source: [TBuserMan.htm (Itty Bitty Computers)](http://www.ittybittycomputers.com/IttyBitty/TinyBasic/TBuserMan.htm) · [Tiny BASIC index](http://www.ittybittycomputers.com/IttyBitty/TinyBasic/index.htm)
- **Tom Pittman, *Tiny BASIC Experimenter's Kit* (1977)**
  - Local copy: [`docs/Pittman_Tiny_BASIC_Experimenters_Kit_1977.pdf`](docs/Pittman_Tiny_BASIC_Experimenters_Kit_1977.pdf)
  - Online source: [TBEK.txt (Itty Bitty Computers)](http://www.ittybittycomputers.com/IttyBitty/TinyBasic/TBEK.txt)
- **Classic Palo Alto Tiny BASIC Test & Creative Computing Games**
  - Local copies: [`examples/patb/PATB-test.txt`](examples/patb/PATB-test.txt), [`examples/patb/BATNUM.BAS`](examples/patb/BATNUM.BAS), [`examples/patb/REVERSE.BAS`](examples/patb/REVERSE.BAS), [`examples/patb/TICTAC.BAS`](examples/patb/TICTAC.BAS)
