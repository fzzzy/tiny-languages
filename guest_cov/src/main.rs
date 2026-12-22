//! Collects real guest-program line coverage across all five `tiny-languages`
//! example programs by running every compiled `execution_tape` binary with
//! `TraceMask::INSTR`, mapping every executed `(FuncId, Pc)` back through the
//! tape's verified `SourceMap`, and writing a JSON coverage summary + per-line
//! hit counts to `coverage/guest-coverage.json`.

use execution_tape::disasm::disassemble_function;
use execution_tape::program::{Pc, Program, SpanId};
use execution_tape::source::SourceMap;
use execution_tape::trace::{CodeLocation, TraceLocation, TraceMask, TraceSink};
use execution_tape::value::FuncId;
use execution_tape::vm::Limits;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Cursor};
use std::path::{Path, PathBuf};

#[derive(Default)]
struct PcHitSink {
    hits: BTreeMap<(u32, Pc), u64>,
}

impl TraceSink for PcHitSink {
    fn mask(&self) -> TraceMask {
        TraceMask::INSTR
    }

    fn instr(
        &mut self,
        _program: &Program,
        location: TraceLocation,
        _next_pc: Pc,
        _span_id: Option<SpanId>,
        _opcode: u16,
    ) {
        *self.hits.entry((location.func.0, location.pc)).or_insert(0) += 1;
    }
}

struct GuestFileReport {
    language: &'static str,
    rel_path: String,
    source: String,
    /// 1-based line -> total execution hits (present for every executable/mapped line).
    line_hits: BTreeMap<usize, u64>,
    executed_instrs: u64,
}

fn collect_line_coverage(
    language: &'static str,
    rel_path: &str,
    source: &str,
    program: &Program,
    source_map: &SourceMap,
    sink: &PcHitSink,
) -> Result<GuestFileReport, Box<dyn std::error::Error>> {
    let bound = source_map.bind(program)?;
    let mut executable_lines: BTreeSet<usize> = BTreeSet::new();
    let mut line_hits: BTreeMap<usize, u64> = BTreeMap::new();

    // Enumerate every instruction in every compiled function and check its mapped source line.
    for (func_idx, _) in program.functions.iter().enumerate() {
        let fid = FuncId(func_idx as u32);
        let dis =
            disassemble_function(program, fid).map_err(|e| format!("disasm failed: {e:?}"))?;
        let mut active_line: Option<usize> = None;
        for instr in dis.instrs() {
            let loc = CodeLocation {
                func: fid,
                pc: instr.pc(),
            };
            if let Some(sr) = bound.lookup(loc) {
                let start_line = sr.start().line;
                executable_lines.insert(start_line);
                active_line = Some(start_line);
            }
            if let Some(line) = active_line
                && let Some(&count) = sink.hits.get(&(fid.0, instr.pc()))
            {
                *line_hits.entry(line).or_insert(0) += count;
            }
        }
    }

    for line in executable_lines {
        line_hits.entry(line).or_insert(0);
    }

    let executed_instrs: u64 = sink.hits.values().copied().sum();
    Ok(GuestFileReport {
        language,
        rel_path: rel_path.to_string(),
        source: source.to_string(),
        line_hits,
        executed_instrs,
    })
}

fn trace_basic(
    root: &Path,
    rel: &str,
    stdin_text: &str,
) -> Result<GuestFileReport, Box<dyn std::error::Error>> {
    let source = std::fs::read_to_string(root.join(rel))?;
    let parsed = tiny_basic::parser::parse_program(&source)?;
    let compiled = tiny_basic::compiler::compile_program(rel, &source, &parsed)?;
    let state = tiny_basic::runtime::BasicHostState::new(
        Cursor::new(stdin_text.as_bytes().to_vec()),
        Vec::<u8>::new(),
    );
    let mut sink = PcHitSink::default();
    let limits = Limits {
        fuel: 10_000_000,
        ..Limits::default()
    };
    tiny_basic::runtime::run_compiled_traced(
        &compiled,
        state,
        limits,
        TraceMask::INSTR,
        Some(&mut sink),
    )?;
    collect_line_coverage(
        "tiny_basic",
        rel,
        &source,
        &compiled.program,
        &compiled.source_map,
        &sink,
    )
}

fn trace_forth(root: &Path, rel: &str) -> Result<GuestFileReport, Box<dyn std::error::Error>> {
    let source = std::fs::read_to_string(root.join(rel))?;
    let parsed = tiny_forth::parser::parse_program(&source)?;
    let (compiled, entry) = tiny_forth::compiler::compile_program(rel, &source, &parsed)?;
    let state = tiny_forth::runtime::ForthHostState::new(io::empty(), Vec::<u8>::new());
    let mut sink = PcHitSink::default();
    let limits = Limits {
        fuel: 10_000_000,
        ..Limits::default()
    };
    tiny_forth::runtime::run_compiled_traced(
        &compiled,
        entry,
        state,
        limits,
        TraceMask::INSTR,
        Some(&mut sink),
    )?;
    collect_line_coverage(
        "tiny_forth",
        rel,
        &source,
        &compiled.program,
        &compiled.source_map,
        &sink,
    )
}

fn trace_lisp(root: &Path, rel: &str) -> Result<GuestFileReport, Box<dyn std::error::Error>> {
    let source = std::fs::read_to_string(root.join(rel))?;
    let exprs = tiny_lisp::parser::parse_program(&source)?;
    let (compiled, entry) = tiny_lisp::compiler::compile_program(rel, &source, &exprs)?;
    let state = tiny_lisp::runtime::LispHostState::new(Vec::<u8>::new());
    let mut sink = PcHitSink::default();
    let limits = Limits {
        fuel: 10_000_000,
        ..Limits::default()
    };
    tiny_lisp::runtime::run_compiled_traced(
        &compiled,
        entry,
        state,
        limits,
        TraceMask::INSTR,
        Some(&mut sink),
    )?;
    collect_line_coverage(
        "tiny_lisp",
        rel,
        &source,
        &compiled.program,
        &compiled.source_map,
        &sink,
    )
}

fn trace_scheme(root: &Path, rel: &str) -> Result<GuestFileReport, Box<dyn std::error::Error>> {
    let source = std::fs::read_to_string(root.join(rel))?;
    let datums = tiny_scheme::parser::parse_program(&source)?;
    let (compiled, entry) = tiny_scheme::compiler::compile_program(rel, &source, &datums)?;
    let state = tiny_scheme::runtime::SchemeHostState::new(Vec::<u8>::new());
    let mut sink = PcHitSink::default();
    let limits = Limits {
        fuel: 10_000_000,
        ..Limits::default()
    };
    tiny_scheme::runtime::run_compiled_traced(
        &compiled,
        entry,
        state,
        limits,
        TraceMask::INSTR,
        Some(&mut sink),
    )?;
    collect_line_coverage(
        "tiny_scheme",
        rel,
        &source,
        &compiled.program,
        &compiled.source_map,
        &sink,
    )
}

fn trace_logo(root: &Path, rel: &str) -> Result<GuestFileReport, Box<dyn std::error::Error>> {
    let source = std::fs::read_to_string(root.join(rel))?;
    let prog = tiny_logo::parser::parse_program(&source)?;
    let (compiled, entry) = tiny_logo::compiler::compile_program(rel, &source, &prog)?;
    let state = tiny_logo::runtime::LogoHostState::new(Vec::<u8>::new());
    let mut sink = PcHitSink::default();
    let limits = Limits {
        fuel: 50_000_000,
        ..Limits::default()
    };
    tiny_logo::runtime::run_compiled_traced(
        &compiled,
        entry,
        state,
        limits,
        TraceMask::INSTR,
        Some(&mut sink),
    )?;
    collect_line_coverage(
        "tiny_logo",
        rel,
        &source,
        &compiled.program,
        &compiled.source_map,
        &sink,
    )
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn write_json(out_path: &Path, reports: &[GuestFileReport]) -> io::Result<()> {
    use std::fmt::Write as _;
    let mut json = String::new();
    json.push_str("{\n  \"files\": [\n");
    for (i, r) in reports.iter().enumerate() {
        let total = r.line_hits.len();
        let covered = r.line_hits.values().filter(|&&c| c > 0).count();
        let pct = if total == 0 {
            100.0
        } else {
            (covered as f64) * 100.0 / (total as f64)
        };
        let _ = writeln!(json, "    {{");
        let _ = writeln!(json, "      \"language\": {},", json_escape(r.language));
        let _ = writeln!(json, "      \"path\": {},", json_escape(&r.rel_path));
        let _ = writeln!(json, "      \"covered\": {covered},");
        let _ = writeln!(json, "      \"total\": {total},");
        let _ = writeln!(json, "      \"percent\": {pct:.2},");
        let _ = writeln!(json, "      \"executed_instrs\": {},", r.executed_instrs);
        let _ = writeln!(json, "      \"source\": {},", json_escape(&r.source));
        json.push_str("      \"line_hits\": {");
        for (j, (line, hits)) in r.line_hits.iter().enumerate() {
            if j > 0 {
                json.push_str(", ");
            }
            let _ = write!(json, "\"{line}\": {hits}");
        }
        json.push_str("}\n");
        if i + 1 < reports.len() {
            json.push_str("    },\n");
        } else {
            json.push_str("    }\n");
        }
    }
    json.push_str("  ]\n}\n");
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(out_path, json)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out_path = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("coverage/guest-coverage.json"));
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("workspace root");

    let reports = vec![
        // Tiny BASIC (5 guest programs!)
        trace_basic(root, "tiny_basic/examples/fibonacci.bas", "")?,
        trace_basic(root, "tiny_basic/examples/patb/PATB-test.txt", "1\n2\n3\n")?,
        trace_basic(root, "tiny_basic/examples/patb/REVERSE.BAS", "0\n0\n0\n")?,
        trace_basic(root, "tiny_basic/examples/patb/BATNUM.BAS", "-1\n")?,
        trace_basic(root, "tiny_basic/examples/patb/TICTAC.BAS", "1\n5\n0\n")?,
        // Tiny Forth
        trace_forth(root, "tiny_forth/examples/fibonacci.fs")?,
        // Tiny Lisp (all 4 classic 1960/1962 programs!)
        trace_lisp(root, "tiny_lisp/examples/metacircular.lisp")?,
        trace_lisp(root, "tiny_lisp/examples/classic_1960.lisp")?,
        trace_lisp(root, "tiny_lisp/examples/diff.lisp")?,
        trace_lisp(root, "tiny_lisp/examples/wang_prover.lisp")?,
        // Tiny Scheme
        trace_scheme(root, "tiny_scheme/examples/sicp_demo.scm")?,
        // Tiny Logo (all 4 turtle graphics programs!)
        trace_logo(root, "tiny_logo/examples/spirograph.logo")?,
        trace_logo(root, "tiny_logo/examples/koch.logo")?,
        trace_logo(root, "tiny_logo/examples/tree.logo")?,
        trace_logo(root, "tiny_logo/examples/polyspi.logo")?,
    ];

    write_json(&out_path, &reports)?;
    eprintln!(
        "Collected guest-program source coverage for {} guest programs -> {}",
        reports.len(),
        out_path.display()
    );
    Ok(())
}
