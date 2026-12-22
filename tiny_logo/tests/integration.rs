use tiny_logo::compiler::compile_program;
use tiny_logo::parser::{compiled_grammar, parse_program};
use tiny_logo::runtime::run_source_captured;

#[test]
fn square_geometry_and_turtle_coordinates() {
    let src = "\
REPEAT 4 [
  FD 100
  RT 90
]
PRINT XCOR
PRINT YCOR
PRINT HEADING
";
    let (out, state) = run_source_captured(src).unwrap();
    assert_eq!(state.segments.len(), 4);
    assert!(state.x.abs() < 1e-9);
    assert!(state.y.abs() < 1e-9);
    assert!(state.heading.abs() < 1e-9 || (state.heading - 360.0).abs() < 1e-9);
    assert_eq!(out, "0\n0\n0\n");
}

#[test]
fn procedures_recursion_make_repcount_and_trig() {
    let src = "\
TO SPIRAL :n :step
  IF :n = 0 [ STOP ]
  FD :step
  RT 90
  SPIRAL :n - 1 :step + 5
END

MAKE \"total 0
REPEAT 5 [
  MAKE \"total :total + REPCOUNT
]
PRINT :total
PRINT ROUND SIN 90
PRINT ROUND COS 0
SPIRAL 4 10
";
    let (out, state) = run_source_captured(src).unwrap();
    assert_eq!(out, "15\n1\n1\n");
    assert_eq!(state.segments.len(), 4);
}

#[test]
fn pen_up_down_colors_arc_and_mixed_case_rejected() {
    let src = "\
SETPENCOLOR \"red
FD 50
PU
FD 50
PD
SETPENCOLOR [10 20 30]
SETPENSIZE 3
ARC 180 40
";
    let (_, state) = run_source_captured(src).unwrap();
    // 1 segment from FD 50 (PU skipped second FD) + arc segments
    assert!(state.segments.len() > 20);
    assert_eq!(state.segments[0].color, (220, 30, 30));
    assert_eq!(state.segments.last().unwrap().color, (10, 20, 30));
    assert!((state.segments.last().unwrap().width - 3.0).abs() < 1e-9);

    // Mixed case keywords are NOT recognized as built-in commands (compile fails as unknown proc)
    assert!(run_source_captured("FoRwArD 10").is_err());
    assert!(!compiled_grammar().effective_rules().is_empty());
}

#[test]
fn examples_compile_bind_source_maps_and_render_png_and_svg() {
    for (name, src, min_segs) in [
        (
            "spirograph.logo",
            include_str!("../examples/spirograph.logo"),
            200,
        ),
        ("koch.logo", include_str!("../examples/koch.logo"), 700),
        ("tree.logo", include_str!("../examples/tree.logo"), 250),
    ] {
        let prog = parse_program(src).unwrap();
        let (compiled, _) = compile_program(name, src, &prog).unwrap();
        assert!(compiled.source_map.bind(&compiled.program).is_ok());

        let (_, state) = run_source_captured(src).unwrap();
        assert!(
            state.segments.len() >= min_segs,
            "{name} drew only {} segments",
            state.segments.len()
        );

        let svg = state.render_svg(400, 400);
        assert!(svg.starts_with("<svg ") && svg.contains("<line "));

        let png = state.render_png(128, 128);
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert!(png.len() > 1000);
    }
}

#[test]
fn deep_self_tail_recursion_runs_in_constant_stack() {
    // execution_tape default max call depth is small (e.g. 64-1024); 25,000 recursive
    // calls ONLY succeed because tiny_logo compiles self-tail-calls into O(1) loops!
    let src = "\
TO COUNTDOWN :n :acc
  IF :n = 0 [
    PRINT :acc
    STOP
  ]
  COUNTDOWN :n - 1 :acc + :n
END

COUNTDOWN 25000 0
";
    let (out, _) = run_source_captured(src).unwrap();
    // 25000 * 25001 / 2 = 312,512,500
    assert_eq!(out, "312512500\n");
}

#[test]
fn polyspi_example_runs_and_renders() {
    let src = include_str!("../examples/polyspi.logo");
    let prog = parse_program(src).unwrap();
    let (compiled, _) = compile_program("polyspi.logo", src, &prog).unwrap();
    assert!(compiled.source_map.bind(&compiled.program).is_ok());
    let (_, state) = run_source_captured(src).unwrap();
    assert!(state.segments.len() > 200);
}
