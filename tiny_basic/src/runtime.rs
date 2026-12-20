//! Host ABI bindings and runner for executing compiled Tiny BASIC tapes on
//! `execution_tape::vm::Vm`.

use crate::compiler::{
    CompiledBasic, SYM_INPUT_NUM, SYM_POP_RET, SYM_PRINT_NL, SYM_PRINT_NUM, SYM_PRINT_SPC,
    SYM_PRINT_STR, SYM_PUSH_RET,
};
use execution_tape::host::{HostContext, HostError, HostSig, ValueRef};
use execution_tape::host_binding::HostFunctions;
use execution_tape::program::ValueType;
use execution_tape::trace::TraceMask;
use execution_tape::value::{FuncId, FuncRef, Value};
use execution_tape::vm::{Limits, TrapInfo, Vm};
use std::collections::VecDeque;
use std::io::{self, BufRead, Write};
use std::sync::Arc;

/// Classic Tiny BASIC print zone width (comma advances to next 14-col stop,
/// matching Dennis Allison's `SPC` behavior).
const PRINT_ZONE: usize = 14;

/// Maximum nested GOSUB depth.
const MAX_GOSUB_DEPTH: usize = 256;

/// Mutable I/O and GOSUB stack state owned by the host during one BASIC run.
pub struct BasicHostState<R, W> {
    pub reader: R,
    pub writer: W,
    /// Optional scripted numeric inputs (used in tests / non-interactive runs).
    pub scripted_inputs: VecDeque<i16>,
    /// Current horizontal column on the output line (for comma zone spacing).
    col: usize,
    /// Runtime GOSUB return-site stack.
    gosub_stack: Vec<i32>,
}

impl<R, W> BasicHostState<R, W> {
    pub fn new(reader: R, writer: W) -> Self {
        Self {
            reader,
            writer,
            scripted_inputs: VecDeque::new(),
            col: 0,
            gosub_stack: Vec::new(),
        }
    }

    pub fn with_inputs(mut self, inputs: impl IntoIterator<Item = i16>) -> Self {
        self.scripted_inputs.extend(inputs);
        self
    }
}

fn host_print_str<R, W: Write>(
    state: &mut BasicHostState<R, W>,
    args: &[ValueRef<'_>],
    _rets: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let [ValueRef::Str(s)] = args else {
        return Err(HostError::Failed);
    };
    state
        .writer
        .write_all(s.as_bytes())
        .map_err(|_| HostError::Failed)?;
    let _ = state.writer.flush();
    for ch in s.chars() {
        if ch == '\n' {
            state.col = 0;
        } else {
            state.col += 1;
        }
    }
    Ok(0)
}

fn host_print_num<R, W: Write>(
    state: &mut BasicHostState<R, W>,
    args: &[ValueRef<'_>],
    _rets: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let [ValueRef::I32(n)] = args else {
        return Err(HostError::Failed);
    };
    let s = format!("{n}");
    state
        .writer
        .write_all(s.as_bytes())
        .map_err(|_| HostError::Failed)?;
    let _ = state.writer.flush();
    state.col += s.len();
    Ok(0)
}

fn host_print_spc<R, W: Write>(
    state: &mut BasicHostState<R, W>,
    _args: &[ValueRef<'_>],
    _rets: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let pad = PRINT_ZONE - (state.col % PRINT_ZONE);
    for _ in 0..pad {
        state
            .writer
            .write_all(b" ")
            .map_err(|_| HostError::Failed)?;
    }
    let _ = state.writer.flush();
    state.col += pad;
    Ok(0)
}

fn host_print_nl<R, W: Write>(
    state: &mut BasicHostState<R, W>,
    _args: &[ValueRef<'_>],
    _rets: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    state
        .writer
        .write_all(b"\n")
        .map_err(|_| HostError::Failed)?;
    let _ = state.writer.flush();
    state.col = 0;
    Ok(0)
}

fn host_input_num<R: BufRead, W: Write>(
    state: &mut BasicHostState<R, W>,
    _args: &[ValueRef<'_>],
    rets: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    if let Some(val) = state.scripted_inputs.pop_front() {
        rets[0] = Value::I32(i32::from(val));
        return Ok(0);
    }
    loop {
        state
            .writer
            .write_all(b"? ")
            .map_err(|_| HostError::Failed)?;
        let _ = state.writer.flush();
        let mut line = String::new();
        let n = state
            .reader
            .read_line(&mut line)
            .map_err(|_| HostError::Failed)?;
        if n == 0 {
            return Err(HostError::Failed);
        }
        state.col = 0;
        if let Ok(parsed) = line.trim().parse::<i16>() {
            rets[0] = Value::I32(i32::from(parsed));
            return Ok(0);
        }
        let _ = state.writer.write_all(b"REDO FROM START\n");
    }
}

fn host_push_ret<R, W>(
    state: &mut BasicHostState<R, W>,
    args: &[ValueRef<'_>],
    _rets: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let [ValueRef::I32(site_id)] = args else {
        return Err(HostError::Failed);
    };
    if state.gosub_stack.len() >= MAX_GOSUB_DEPTH {
        return Err(HostError::Failed);
    }
    state.gosub_stack.push(*site_id);
    Ok(0)
}

fn host_pop_ret<R, W>(
    state: &mut BasicHostState<R, W>,
    _args: &[ValueRef<'_>],
    rets: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let Some(site_id) = state.gosub_stack.pop() else {
        // Return 0 so the compiled RETURN ladder traps with TRAP_BAD_RETURN
        rets[0] = Value::I32(0);
        return Ok(0);
    };
    rets[0] = Value::I32(site_id);
    Ok(0)
}

/// Build the `HostFunctions` registry for Tiny BASIC tapes.
pub fn build_host_functions<R: BufRead + 'static, W: Write + 'static>()
-> HostFunctions<BasicHostState<R, W>> {
    let mut funcs = HostFunctions::new();
    funcs
        .register(
            SYM_PRINT_STR,
            HostSig {
                args: vec![ValueType::Str],
                rets: vec![],
            },
            host_print_str,
        )
        .expect("register print_str");
    funcs
        .register(
            SYM_PRINT_NUM,
            HostSig {
                args: vec![ValueType::I32],
                rets: vec![],
            },
            host_print_num,
        )
        .expect("register print_num");
    funcs
        .register(
            SYM_PRINT_SPC,
            HostSig {
                args: vec![],
                rets: vec![],
            },
            host_print_spc,
        )
        .expect("register print_spc");
    funcs
        .register(
            SYM_PRINT_NL,
            HostSig {
                args: vec![],
                rets: vec![],
            },
            host_print_nl,
        )
        .expect("register print_nl");
    funcs
        .register(
            SYM_INPUT_NUM,
            HostSig {
                args: vec![],
                rets: vec![ValueType::I32],
            },
            host_input_num,
        )
        .expect("register input_num");
    funcs
        .register(
            SYM_PUSH_RET,
            HostSig {
                args: vec![ValueType::I32],
                rets: vec![],
            },
            host_push_ret,
        )
        .expect("register push_ret");
    funcs
        .register(
            SYM_POP_RET,
            HostSig {
                args: vec![],
                rets: vec![ValueType::I32],
            },
            host_pop_ret,
        )
        .expect("register pop_ret");
    funcs
}

/// Run a compiled Tiny BASIC tape with the given host state and VM limits.
pub fn run_compiled<R: BufRead + 'static, W: Write + 'static>(
    compiled: &CompiledBasic,
    state: BasicHostState<R, W>,
    limits: Limits,
) -> Result<Vm<execution_tape::host_binding::BoundHost<BasicHostState<R, W>>>, TrapInfo> {
    let funcs = build_host_functions::<R, W>();
    let verified = Arc::new(compiled.verified.clone());
    let bindings = funcs
        .bind(&verified)
        .expect("Tiny BASIC host signatures match");
    let mut vm = Vm::new(bindings.with_state(state), limits);
    let unit = vm
        .install(verified)
        .expect("install verified Tiny BASIC unit");
    vm.run(FuncRef::new(unit, FuncId(0)), &[], TraceMask::NONE, None)?;
    Ok(vm)
}

/// Convenience helper: parse, compile, and run Tiny BASIC source in memory,
/// returning captured stdout.
pub fn run_source_captured(
    source: &str,
    inputs: impl IntoIterator<Item = i16>,
) -> Result<String, Box<dyn std::error::Error>> {
    let parsed = crate::parser::parse_program(source)?;
    let compiled = crate::compiler::compile_program("inline.bas", source, &parsed)?;
    let state = BasicHostState::new(io::empty(), Vec::<u8>::new()).with_inputs(inputs);
    let limits = Limits {
        fuel: 1_000_000,
        ..Limits::default()
    };
    let vm = run_compiled(&compiled, state, limits)?;
    Ok(String::from_utf8(vm.host().state().writer.clone())?)
}
