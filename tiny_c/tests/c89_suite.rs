use execution_tape::vm::Trap;
use tiny_c::compiler::{TRAP_DIV_ZERO, compile_program};
use tiny_c::parser::parse_program;
use tiny_c::runtime::{CHostState, run_compiled, run_source_captured};

#[test]
fn arithmetic_precedence_bitwise_and_shifts() {
    let src = r#"
int main(void) {
    int a = 3 + 2 * 5;
    int b = (3 + 2) * 5;
    int c = -7 + 10;
    int d = 20 / 3;
    int e = 20 % 3;
    int f = (1 << 5) | (0x0F & 0x06) ^ 0x03;
    int g = (32 >> 2) + (~0 + 2);
    printf("%d %d %d %d %d %d %d\n", a, b, c, d, e, f, g);
    return 0;
}
"#;
    let (code, out) = run_source_captured(src, []).unwrap();
    assert_eq!(code, 0);
    assert_eq!(out, "13 25 3 6 2 37 9\n");
}

#[test]
fn short_circuit_logical_and_ternary() {
    let src = r#"
int side = 0;

int bump(int v) {
    side++;
    return v;
}

int main(void) {
    int r1 = 0 && bump(1);
    int r2 = 1 || bump(1);
    int r3 = 1 && bump(7);
    int r4 = 0 || bump(0);
    int t = (r3 ? 100 : 200) + (r4 ? 10 : 20);
    printf("%d %d %d %d side=%d t=%d\n", r1, r2, r3, r4, side, t);
    return 0;
}
"#;
    let (code, out) = run_source_captured(src, []).unwrap();
    assert_eq!(code, 0);
    assert_eq!(out, "0 1 1 0 side=2 t=120\n");
}

#[test]
fn control_flow_loops_break_continue_and_switch_fallthrough() {
    let src = r#"
int classify(int x) {
    int acc = 0;
    switch (x) {
        case 1:
            acc += 10;
            /* intentional C89 fall-through */
        case 2:
            acc += 20;
            break;
        case 3:
            acc = 99;
            break;
        default:
            acc = -1;
            break;
    }
    return acc;
}

int main(void) {
    int i, sum = 0;
    for (i = 0; i < 10; i++) {
        if (i % 2 == 0) continue;
        if (i == 9) break;
        sum += i;
    }
    i = 0;
    do {
        i++;
    } while (i < 4);

    printf("sum=%d do=%d sw=%d,%d,%d,%d\n",
        sum, i, classify(1), classify(2), classify(3), classify(9));
    return 0;
}
"#;
    let (code, out) = run_source_captured(src, []).unwrap();
    assert_eq!(code, 0);
    assert_eq!(out, "sum=16 do=4 sw=30,20,99,-1\n");
}

#[test]
fn pointers_arrays_pointer_arithmetic_and_sizeof() {
    let src = r#"
void swap(int *a, int *b) {
    int tmp = *a;
    *a = *b;
    *b = tmp;
}

int sum_ptr(int *p, int n) {
    int total = 0;
    int *end = p + n;
    while (p < end) {
        total += *p++;
    }
    return total;
}

int main(void) {
    int arr[5] = { 10, 20, 30, 40, 50 };
    int *p = &arr[1];
    swap(&arr[0], &arr[4]);
    printf("sum=%d diff=%ld idx=%d sz=%ld,%ld\n",
        sum_ptr(arr, 5),
        (long)(&arr[4] - p),
        2[arr],
        (long)sizeof(arr),
        (long)sizeof(int));
    return 0;
}
"#;
    let (code, out) = run_source_captured(src, []).unwrap();
    assert_eq!(code, 0);
    assert_eq!(out, "sum=150 diff=3 idx=30 sz=20,4\n");
}

#[test]
fn structs_enums_typedefs_and_arrow_operator() {
    let src = r#"
enum Color { RED = 1, GREEN, BLUE = 10 };

struct Vec2 {
    int x;
    int y;
};

typedef struct Vec2 Point;

void move_pt(Point *p, int dx, int dy) {
    p->x += dx;
    p->y += dy;
}

int main(void) {
    Point pt;
    pt.x = RED;
    pt.y = GREEN;
    move_pt(&pt, BLUE, -5);
    printf("(%d,%d) sz=%ld\n", pt.x, pt.y, (long)sizeof(struct Vec2));
    return 0;
}
"#;
    let (code, out) = run_source_captured(src, []).unwrap();
    assert_eq!(code, 0);
    assert_eq!(out, "(11,-3) sz=8\n");
}

#[test]
fn heap_malloc_strings_and_stdlib() {
    let src = r#"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int main(void) {
    char *buf = (char *)malloc(32);
    int *nums = (int *)calloc(4, sizeof(int));
    strcpy(buf, "hello");
    buf[0] = 'H';
    nums[2] = 77;
    printf("%s len=%ld cmp=%d num=%d\n",
        buf, (long)strlen(buf), strcmp(buf, "Hello"), nums[2]);
    free(buf);
    free(nums);
    return 0;
}
"#;
    let (code, out) = run_source_captured(src, []).unwrap();
    assert_eq!(code, 0);
    assert_eq!(out, "Hello len=5 cmp=0 num=77\n");
}

#[test]
fn signed_and_unsigned_widths_and_exit() {
    let src = r#"
int main(void) {
    unsigned char uc = 250;
    signed char sc = -6;
    unsigned short us = 65530;
    uc += 10;
    us += 10;
    printf("%d %d %d\n", uc, sc, us);
    exit(42);
    printf("unreachable\n");
    return 0;
}
"#;
    let (code, out) = run_source_captured(src, []).unwrap();
    assert_eq!(code, 42);
    assert_eq!(out, "4 -6 4\n");
}

#[test]
fn division_by_zero_traps_cleanly() {
    let src = "int main(void) { int z = 0; return 10 / z; }\n";
    let parsed = parse_program(src).unwrap();
    let (compiled, entry) = compile_program("div0.c", src, &parsed).unwrap();
    let state = CHostState::new(std::io::empty(), Vec::<u8>::new(), &compiled.data_segment);
    let err = run_compiled(&compiled, entry, state, Default::default()).unwrap_err();
    assert!(matches!(err.trap, Trap::TrapCode(TRAP_DIV_ZERO)));
}

#[test]
fn examples_run_cleanly() {
    let fib_src = include_str!("../examples/fibonacci.c");
    let (code, out) = run_source_captured(fib_src, []).unwrap();
    assert_eq!(code, 0);
    assert!(out.contains("fib(10) = 55\n"));

    let qs_src = include_str!("../examples/quicksort.c");
    let (code, out) = run_source_captured(qs_src, []).unwrap();
    assert_eq!(code, 0);
    assert!(out.starts_with("1 3 7 15 19 28 42 99 \n"));
}

#[test]
fn external_symbols_lower_to_host_call() {
    let src = r#"
extern int Mac_TickCount(void);
extern void Mac_MoveTo(int x, int y);

int helper(int n) {
    return n + 1;
}

int main(void) {
    int t = Mac_TickCount();
    Mac_MoveTo(10, helper(t));
    return 0;
}
"#;
    let parsed = parse_program(src).unwrap();
    let (compiled, _entry) = compile_program("ext.c", src, &parsed).unwrap();
    let syms: Vec<&str> = compiled
        .external_imports
        .iter()
        .map(|e| e.symbol.as_str())
        .collect();
    assert_eq!(syms, vec!["Mac_TickCount", "Mac_MoveTo"]);
    let disasm = format!("{}", execution_tape::disasm::disassemble(&compiled.program));
    assert!(disasm.contains("host_call") && disasm.contains("Mac_TickCount"));
    assert!(disasm.contains("Mac_MoveTo"));
    // Defined function `helper` compiles to a direct `call f0`, not a host_call!
    assert!(disasm.contains("call eff_out=r0, f0"));
}
