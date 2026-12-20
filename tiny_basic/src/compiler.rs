//! Compiles Tiny BASIC (literal and computed expression GOTO/GOSUB) directly to verified `execution_tape`
//! bytecode with exact `SourceMap` spans and narrow typed host calls for I/O.
//!
//! Architecture:
//! - Variables A..Z live in VM computation globals 0..26 (`I32`, wrapped to 16-bit
//!   signed two's complement after every arithmetic op so classic Tiny BASIC
//!   `±32767` semantics hold identically across platforms).
//! - Literal `GOTO N` compiles directly to a verified `jmp` to line `N`'s label.
//! - Literal `GOSUB N` / `RETURN` compiles via a small return-site ID stack kept
//!   on the host (`tb.push_ret` / `tb.pop_ret`), with a shared `RETURN` dispatch
//!   ladder in the compiled function — so arbitrary BASIC subroutines (including
//!   falling through across line numbers, nested `GOSUB`s, and `IF ... THEN RETURN`)
//!   verify cleanly as a single SSA-valid `execution_tape` CFG!
//! - I/O (`PRINT`, `INPUT`) uses narrow typed host calls (`tb.print_str`,
//!   `tb.print_num`, `tb.print_spc`, `tb.print_nl`, `tb.input_num`), making every
//!   Tiny BASIC run deterministically recordable and replayable!

use crate::ast::{BasicProgram, BinOp, Expr, ExprKind, Line, PrintItem, RelOp, Stmt};
use execution_tape::asm::{Asm, FunctionSig, Label, ProgramBuilder, Reg};
use execution_tape::host::HostSig;
use execution_tape::program::{HostSigId, Pc, Program, ValueType};
use execution_tape::source::{SourceDocument, SourceId, SourceLimits, SourceMap, SourceMapping};
use execution_tape::trace::CodeLocation;
use execution_tape::verifier::VerifiedProgram;
use std::collections::HashMap;
use std::fmt;
use std::ops::Range;

/// Host ABI symbols used by compiled Tiny BASIC programs.
pub const SYM_PRINT_STR: &str = "tb.print_str";
pub const SYM_PRINT_NUM: &str = "tb.print_num";
pub const SYM_PRINT_SPC: &str = "tb.print_spc";
pub const SYM_PRINT_NL: &str = "tb.print_nl";
pub const SYM_INPUT_NUM: &str = "tb.input_num";
pub const SYM_PUSH_RET: &str = "tb.push_ret";
pub const SYM_POP_RET: &str = "tb.pop_ret";

/// Trap code raised if `RETURN` executes with an empty GOSUB stack or unknown site.
pub const TRAP_BAD_RETURN: u32 = 1;
/// Trap code raised if a computed `GOTO`/`GOSUB` evaluates to a nonexistent line number.
pub const TRAP_BAD_TARGET: u32 = 2;

/// Reserved VM global slot holding the dynamic target line number for computed GOTO/GOSUB.
const GLOBAL_DISPATCH_TARGET: u32 = 26;

#[derive(Debug)]
pub struct CompileError {
    pub message: String,
    pub range: Option<Range<usize>>,
}

impl fmt::Display for CompileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(r) = &self.range {
            write!(
                f,
                "compile error at bytes {}..{}: {}",
                r.start, r.end, self.message
            )
        } else {
            write!(f, "compile error: {}", self.message)
        }
    }
}

impl std::error::Error for CompileError {}

/// A compiled and statically verified Tiny BASIC tape + its exact source map.
pub struct CompiledBasic {
    pub program: Program,
    pub verified: VerifiedProgram,
    pub source_map: SourceMap,
}

struct HostImports {
    print_str: HostSigId,
    print_num: HostSigId,
    print_spc: HostSigId,
    print_nl: HostSigId,
    input_num: HostSigId,
    push_ret: HostSigId,
    pop_ret: HostSigId,
}

struct Compiler {
    builder: ProgramBuilder,
    imports: HostImports,
    asm: Asm,
    /// Map of BASIC line number -> Label in `asm`.
    line_labels: HashMap<u16, Label>,
    /// Label jumped to by `END` (or falling off the last line).
    end_label: Label,
    /// Shared `RETURN` dispatch label (emitted once if any `RETURN` or `GOSUB` exists).
    return_label: Label,
    /// Shared dynamic target dispatch label for computed `GOTO <expr>` / `GOSUB <expr>`.
    dispatch_label: Label,
    /// Whether any statement jumped through `dispatch_label`.
    uses_computed_dispatch: bool,
    /// Ordered `(line_number, label)` pairs for the computed target dispatch ladder.
    ordered_lines: Vec<(u16, Label)>,
    /// Each `GOSUB` registers `(return_site_id, resume_label)` for the `RETURN` ladder.
    gosub_returns: Vec<(i32, Label)>,
    /// Recorded `(pc, byte_range)` pairs for building the `SourceMap`.
    ranges: Vec<(Pc, Range<usize>)>,
    /// Preallocated constant registers initialized in the entry prelude.
    r_shift16: Reg,
    r_zero: Reg,
}

impl Compiler {
    fn new(name: &str, program: &BasicProgram) -> Result<Self, CompileError> {
        let mut builder = ProgramBuilder::new();
        builder.set_program_name(name);

        let imports = HostImports {
            print_str: builder.host_sig_for(
                SYM_PRINT_STR,
                HostSig {
                    args: vec![ValueType::Str],
                    rets: vec![],
                },
            ),
            print_num: builder.host_sig_for(
                SYM_PRINT_NUM,
                HostSig {
                    args: vec![ValueType::I32],
                    rets: vec![],
                },
            ),
            print_spc: builder.host_sig_for(
                SYM_PRINT_SPC,
                HostSig {
                    args: vec![],
                    rets: vec![],
                },
            ),
            print_nl: builder.host_sig_for(
                SYM_PRINT_NL,
                HostSig {
                    args: vec![],
                    rets: vec![],
                },
            ),
            input_num: builder.host_sig_for(
                SYM_INPUT_NUM,
                HostSig {
                    args: vec![],
                    rets: vec![ValueType::I32],
                },
            ),
            push_ret: builder.host_sig_for(
                SYM_PUSH_RET,
                HostSig {
                    args: vec![ValueType::I32],
                    rets: vec![],
                },
            ),
            pop_ret: builder.host_sig_for(
                SYM_POP_RET,
                HostSig {
                    args: vec![],
                    rets: vec![ValueType::I32],
                },
            ),
        };

        let mut asm = Asm::new();
        // Register 0 is always Reg::EFFECT (Unit).
        asm.set_register_types(vec![ValueType::Unit]);

        let r_zero = asm.alloc_register(ValueType::I32);
        let r_shift16 = asm.alloc_register(ValueType::I32);
        asm.const_i32(r_zero, 0);
        asm.const_i32(r_shift16, 16);

        // Initialize all 26 Tiny BASIC variables A..Z (globals 0..26) plus the
        // computed GOTO/GOSUB dispatch slot (global 26) to 0.
        for var in 0..=GLOBAL_DISPATCH_TARGET {
            asm.global_set(var, r_zero);
        }

        let mut line_labels = HashMap::new();
        let mut ordered_lines = Vec::with_capacity(program.lines.len());
        for line in &program.lines {
            let lbl = asm.label_named(&format!("line_{}", line.number));
            line_labels.insert(line.number, lbl);
            ordered_lines.push((line.number, lbl));
        }
        let end_label = asm.label_named("end");
        let return_label = asm.label_named("return_dispatch");
        let dispatch_label = asm.label_named("line_dispatch");

        Ok(Self {
            builder,
            imports,
            asm,
            line_labels,
            end_label,
            return_label,
            dispatch_label,
            uses_computed_dispatch: false,
            ordered_lines,
            gosub_returns: Vec::new(),
            ranges: Vec::new(),
            r_shift16,
            r_zero,
        })
    }

    fn note_span(&mut self, range: &Range<usize>) {
        self.ranges.push((self.asm.pc(), range.clone()));
    }

    /// Sign-extend the low 16 bits of an `I32` register to emulate exact 16-bit
    /// signed Tiny BASIC arithmetic (`(x << 16) >> 16`).
    fn wrap_i16(&mut self, val: Reg) -> Reg {
        let shifted = self.asm.alloc_register(ValueType::I32);
        let wrapped = self.asm.alloc_register(ValueType::I32);
        self.asm.i32_shl(shifted, val, self.r_shift16);
        self.asm.i32_shr(wrapped, shifted, self.r_shift16);
        wrapped
    }

    fn emit_expr(&mut self, expr: &Expr) -> Reg {
        match &expr.kind {
            ExprKind::Number(n) => {
                let dst = self.asm.alloc_register(ValueType::I32);
                self.note_span(&expr.range);
                self.asm.const_i32(dst, i32::from(*n));
                dst
            }
            ExprKind::Var(v) => {
                let dst = self.asm.alloc_register(ValueType::I32);
                self.note_span(&expr.range);
                self.asm.global_get(dst, u32::from(*v));
                dst
            }
            ExprKind::Neg(inner) => {
                let v = self.emit_expr(inner);
                let raw = self.asm.alloc_register(ValueType::I32);
                self.note_span(&expr.range);
                self.asm.i32_sub(raw, self.r_zero, v);
                self.wrap_i16(raw)
            }
            ExprKind::Binary { op, lhs, rhs } => {
                let a = self.emit_expr(lhs);
                let b = self.emit_expr(rhs);
                let raw = self.asm.alloc_register(ValueType::I32);
                self.note_span(&expr.range);
                match op {
                    BinOp::Add => {
                        self.asm.i32_add(raw, a, b);
                    }
                    BinOp::Sub => {
                        self.asm.i32_sub(raw, a, b);
                    }
                    BinOp::Mul => {
                        self.asm.i32_mul(raw, a, b);
                    }
                    BinOp::Div => {
                        self.asm.i32_div(raw, a, b);
                    }
                }
                self.wrap_i16(raw)
            }
        }
    }

    fn emit_relop(&mut self, lhs: Reg, op: RelOp, rhs: Reg) -> Reg {
        let cond = self.asm.alloc_register(ValueType::Bool);
        match op {
            RelOp::Eq => {
                self.asm.i32_eq(cond, lhs, rhs);
                cond
            }
            RelOp::Ne => {
                let eq = self.asm.alloc_register(ValueType::Bool);
                self.asm.i32_eq(eq, lhs, rhs);
                self.asm.bool_not(cond, eq);
                cond
            }
            RelOp::Lt => {
                self.asm.i32_lt(cond, lhs, rhs);
                cond
            }
            RelOp::Le => {
                self.asm.i32_le(cond, lhs, rhs);
                cond
            }
            RelOp::Gt => {
                self.asm.i32_gt(cond, lhs, rhs);
                cond
            }
            RelOp::Ge => {
                self.asm.i32_ge(cond, lhs, rhs);
                cond
            }
        }
    }

    /// Emit `stmt`. Returns `true` if control can fall through to `next_label`.
    fn emit_stmt(
        &mut self,
        stmt: &Stmt,
        range: &Range<usize>,
        next_label: Label,
    ) -> Result<bool, CompileError> {
        match stmt {
            Stmt::Rem(_) => Ok(true),
            Stmt::Print(items) => {
                for (idx, item) in items.iter().enumerate() {
                    if idx > 0 {
                        self.note_span(range);
                        self.asm.host_call(
                            Reg::EFFECT,
                            self.imports.print_spc,
                            Reg::EFFECT,
                            &[],
                            &[],
                        );
                    }
                    match item {
                        PrintItem::Str(s) => {
                            let cid = self.builder.const_str(s);
                            let r = self.asm.alloc_register(ValueType::Str);
                            self.note_span(range);
                            self.asm.const_pool(r, cid);
                            self.asm.host_call(
                                Reg::EFFECT,
                                self.imports.print_str,
                                Reg::EFFECT,
                                &[r],
                                &[],
                            );
                        }
                        PrintItem::Expr(e) => {
                            let r = self.emit_expr(e);
                            self.note_span(&e.range);
                            self.asm.host_call(
                                Reg::EFFECT,
                                self.imports.print_num,
                                Reg::EFFECT,
                                &[r],
                                &[],
                            );
                        }
                    }
                }
                self.note_span(range);
                self.asm
                    .host_call(Reg::EFFECT, self.imports.print_nl, Reg::EFFECT, &[], &[]);
                Ok(true)
            }
            Stmt::Let { var, expr } => {
                let val = self.emit_expr(expr);
                self.note_span(range);
                self.asm.global_set(u32::from(*var), val);
                Ok(true)
            }
            Stmt::Input(vars) => {
                for &v in vars {
                    let raw = self.asm.alloc_register(ValueType::I32);
                    self.note_span(range);
                    self.asm.host_call(
                        Reg::EFFECT,
                        self.imports.input_num,
                        Reg::EFFECT,
                        &[],
                        &[raw],
                    );
                    let wrapped = self.wrap_i16(raw);
                    self.asm.global_set(u32::from(v), wrapped);
                }
                Ok(true)
            }
            Stmt::Goto(target_expr) => {
                if let ExprKind::Number(n) = target_expr.kind {
                    let target = u16::try_from(n).ok();
                    let Some(lbl) = target.and_then(|t| self.line_labels.get(&t).copied()) else {
                        return Err(CompileError {
                            message: format!("GOTO target line {n} does not exist"),
                            range: Some(range.clone()),
                        });
                    };
                    self.note_span(range);
                    self.asm.jmp(lbl);
                } else {
                    let r_target = self.emit_expr(target_expr);
                    self.note_span(range);
                    self.asm.global_set(GLOBAL_DISPATCH_TARGET, r_target);
                    self.uses_computed_dispatch = true;
                    self.asm.jmp(self.dispatch_label);
                }
                Ok(false)
            }
            Stmt::Gosub(target_expr) => {
                // Fast-path compile-time check for constant literal targets
                let direct_lbl = if let ExprKind::Number(n) = target_expr.kind {
                    let target = u16::try_from(n).ok();
                    let Some(lbl) = target.and_then(|t| self.line_labels.get(&t).copied()) else {
                        return Err(CompileError {
                            message: format!("GOSUB target line {n} does not exist"),
                            range: Some(range.clone()),
                        });
                    };
                    Some(lbl)
                } else {
                    None
                };

                let site_id =
                    i32::try_from(self.gosub_returns.len() + 1).map_err(|_| CompileError {
                        message: "too many GOSUB sites".into(),
                        range: Some(range.clone()),
                    })?;
                let resume_lbl = self.asm.label_named(&format!("gosub_ret_{site_id}"));
                self.gosub_returns.push((site_id, resume_lbl));

                // Evaluate computed target BEFORE pushing the return site (so if
                // target evaluation itself traps, e.g. divide by zero, stack stays clean)
                let computed_reg = if direct_lbl.is_none() {
                    Some(self.emit_expr(target_expr))
                } else {
                    None
                };

                let r_id = self.asm.alloc_register(ValueType::I32);
                self.note_span(range);
                self.asm.const_i32(r_id, site_id);
                self.asm.host_call(
                    Reg::EFFECT,
                    self.imports.push_ret,
                    Reg::EFFECT,
                    &[r_id],
                    &[],
                );

                if let Some(lbl) = direct_lbl {
                    self.asm.jmp(lbl);
                } else {
                    let r_target = computed_reg.expect("computed target register");
                    self.asm.global_set(GLOBAL_DISPATCH_TARGET, r_target);
                    self.uses_computed_dispatch = true;
                    self.asm.jmp(self.dispatch_label);
                }

                // Resume point after the matching RETURN transfers back here
                self.asm.place(resume_lbl).map_err(|e| CompileError {
                    message: format!("label placement error: {e}"),
                    range: Some(range.clone()),
                })?;
                Ok(true)
            }
            Stmt::Return => {
                self.note_span(range);
                self.asm.jmp(self.return_label);
                Ok(false)
            }
            Stmt::End => {
                self.note_span(range);
                self.asm.jmp(self.end_label);
                Ok(false)
            }
            Stmt::If {
                lhs,
                op,
                rhs,
                then_stmt,
            } => {
                let a = self.emit_expr(lhs);
                let b = self.emit_expr(rhs);
                self.note_span(range);
                let cond = self.emit_relop(a, *op, b);
                let then_lbl = self.asm.label();
                self.asm.br(cond, then_lbl, next_label);
                self.asm.place(then_lbl).map_err(|e| CompileError {
                    message: format!("label placement error: {e}"),
                    range: Some(range.clone()),
                })?;
                let falls = self.emit_stmt(then_stmt, range, next_label)?;
                if falls {
                    self.asm.jmp(next_label);
                }
                Ok(false)
            }
        }
    }

    fn emit_lines(&mut self, lines: &[Line]) -> Result<(), CompileError> {
        if let Some(first) = lines.first() {
            let first_lbl = self.line_labels[&first.number];
            self.asm.jmp(first_lbl);
        } else {
            self.asm.jmp(self.end_label);
        }

        for (idx, line) in lines.iter().enumerate() {
            let this_lbl = self.line_labels[&line.number];
            let next_lbl = lines
                .get(idx + 1)
                .map(|l| self.line_labels[&l.number])
                .unwrap_or(self.end_label);

            self.asm.place(this_lbl).map_err(|e| CompileError {
                message: format!("label placement error: {e}"),
                range: Some(line.range.clone()),
            })?;
            let falls = self.emit_stmt(&line.stmt, &line.range, next_lbl)?;
            if falls {
                self.asm.jmp(next_lbl);
            }
        }

        // Emit shared RETURN dispatch block (only reachable if RETURN was emitted)
        self.asm
            .place(self.return_label)
            .map_err(|e| CompileError {
                message: format!("label placement error: {e}"),
                range: None,
            })?;
        if self.gosub_returns.is_empty() {
            self.asm.trap(TRAP_BAD_RETURN);
        } else {
            let ret_id = self.asm.alloc_register(ValueType::I32);
            self.asm.host_call(
                Reg::EFFECT,
                self.imports.pop_ret,
                Reg::EFFECT,
                &[],
                &[ret_id],
            );
            let returns = self.gosub_returns.clone();
            for (site_id, target_lbl) in returns {
                let c_id = self.asm.alloc_register(ValueType::I32);
                let is_match = self.asm.alloc_register(ValueType::Bool);
                let next_check = self.asm.label();
                self.asm.const_i32(c_id, site_id);
                self.asm.i32_eq(is_match, ret_id, c_id);
                self.asm.br(is_match, target_lbl, next_check);
                self.asm.place(next_check).map_err(|e| CompileError {
                    message: format!("label placement error: {e}"),
                    range: None,
                })?;
            }
            self.asm.trap(TRAP_BAD_RETURN);
        }

        // Emit shared computed GOTO/GOSUB target dispatch block
        self.asm
            .place(self.dispatch_label)
            .map_err(|e| CompileError {
                message: format!("label placement error: {e}"),
                range: None,
            })?;
        if !self.uses_computed_dispatch || self.ordered_lines.is_empty() {
            self.asm.trap(TRAP_BAD_TARGET);
        } else {
            let target_reg = self.asm.alloc_register(ValueType::I32);
            self.asm.global_get(target_reg, GLOBAL_DISPATCH_TARGET);
            let lines = self.ordered_lines.clone();
            for (line_num, target_lbl) in lines {
                let c_num = self.asm.alloc_register(ValueType::I32);
                let is_match = self.asm.alloc_register(ValueType::Bool);
                let next_check = self.asm.label();
                self.asm.const_i32(c_num, i32::from(line_num));
                self.asm.i32_eq(is_match, target_reg, c_num);
                self.asm.br(is_match, target_lbl, next_check);
                self.asm.place(next_check).map_err(|e| CompileError {
                    message: format!("label placement error: {e}"),
                    range: None,
                })?;
            }
            self.asm.trap(TRAP_BAD_TARGET);
        }

        // Emit unified END block
        self.asm.place(self.end_label).map_err(|e| CompileError {
            message: format!("label placement error: {e}"),
            range: None,
        })?;
        self.asm.ret(Reg::EFFECT, &[]);
        Ok(())
    }

    fn finish(mut self, name: String, source: String) -> Result<CompiledBasic, CompileError> {
        let entry = self
            .builder
            .push_function_checked(
                self.asm,
                FunctionSig {
                    arg_types: vec![],
                    ret_types: vec![],
                },
            )
            .map_err(|e| CompileError {
                message: format!("bytecode build failed: {e}"),
                range: None,
            })?;
        let _ = self.builder.set_function_name(entry, "main");
        let verified = self.builder.build_verified().map_err(|e| CompileError {
            message: format!("execution_tape verification failed: {e}"),
            range: None,
        })?;
        let program = verified.program().clone();
        let mappings = self
            .ranges
            .into_iter()
            .map(|(pc, range)| SourceMapping {
                location: CodeLocation { func: entry, pc },
                document: SourceId(0),
                range,
            })
            .collect();
        let source_map = SourceMap::new(
            &program,
            vec![SourceDocument { name, text: source }],
            mappings,
            SourceLimits::default(),
        )
        .map_err(|e| CompileError {
            message: format!("source map error: {e}"),
            range: None,
        })?;
        Ok(CompiledBasic {
            program,
            verified,
            source_map,
        })
    }
}

/// Compile a parsed Tiny BASIC program into verified `execution_tape` bytecode.
pub fn compile_program(
    name: impl Into<String>,
    source: impl Into<String>,
    program: &BasicProgram,
) -> Result<CompiledBasic, CompileError> {
    let name = name.into();
    let source = source.into();
    let mut compiler = Compiler::new(&name, program)?;
    compiler.emit_lines(&program.lines)?;
    compiler.finish(name, source)
}
