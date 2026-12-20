//! Host ABI bindings and runner for executing compiled Forth-2012 tapes on
//! `execution_tape::vm::Vm`.

use crate::compiler::{
    CELL_BYTES, CompiledForth, SYM_2DROP, SYM_2DUP, SYM_2OVER, SYM_2SWAP, SYM_ABORT, SYM_ALLOC_STR,
    SYM_ALLOC_VAR, SYM_ALLOT, SYM_CFETCH, SYM_COMMA, SYM_CR, SYM_CSTORE, SYM_DEPTH, SYM_DO_I,
    SYM_DO_J, SYM_DO_PUSH, SYM_DO_STEP, SYM_DO_UNLOOP, SYM_DOT, SYM_DOT_S, SYM_DROP, SYM_DUP,
    SYM_EMIT, SYM_FETCH, SYM_FROM_R, SYM_HERE, SYM_KEY, SYM_NIP, SYM_OVER, SYM_PICK, SYM_POP,
    SYM_PRINT_STR, SYM_PUSH, SYM_QDUP, SYM_R_FETCH, SYM_ROT, SYM_SET_BASE, SYM_STORE, SYM_SWAP,
    SYM_TO_R, SYM_TUCK, SYM_TYPE, SYM_UDOT,
};
use execution_tape::host::{HostContext, HostError, HostSig, ValueRef};
use execution_tape::host_binding::HostFunctions;
use execution_tape::program::ValueType;
use execution_tape::trace::TraceMask;
use execution_tape::value::{FuncId, FuncRef, Value};
use execution_tape::vm::{Limits, TrapInfo, Vm};
use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::sync::Arc;

/// Default linear Forth data space size in bytes (64 KiB).
const DEFAULT_MEM_BYTES: usize = 65_536;

/// Maximum data/return/loop stack depth.
const MAX_STACK: usize = 4096;

#[derive(Debug, Clone, Copy)]
struct DoFrame {
    limit: i64,
    index: i64,
}

/// Mutable Forth VM state (data stack, return stack, DO/LOOP stack, linear
/// byte/cell memory, numeric base, and I/O streams).
pub struct ForthHostState<R, W> {
    pub reader: R,
    pub writer: W,
    /// Optional scripted input bytes for `KEY`.
    pub scripted_keys: VecDeque<u8>,
    /// Forth parameter / data stack.
    pub data_stack: Vec<i64>,
    /// Forth return stack (`>R`, `R>`, `R@`).
    pub return_stack: Vec<i64>,
    /// Active `DO ... LOOP` frames (`I`, `J`, `LEAVE`, `UNLOOP`).
    do_stack: Vec<DoFrame>,
    /// Linear byte-addressed Forth data space (`@`, `!`, `C@`, `C!`, `HERE`, `ALLOT`, `,`, `S"`).
    pub memory: Vec<u8>,
    /// Current `HERE` allocation pointer (byte offset into `memory`).
    pub here: usize,
    /// Active numeric output radix (`DECIMAL` = 10, `HEX` = 16).
    pub base: u32,
}

impl<R, W> ForthHostState<R, W> {
    pub fn new(reader: R, writer: W) -> Self {
        Self {
            reader,
            writer,
            scripted_keys: VecDeque::new(),
            data_stack: Vec::new(),
            return_stack: Vec::new(),
            do_stack: Vec::new(),
            memory: vec![0u8; DEFAULT_MEM_BYTES],
            here: 0,
            base: 10,
        }
    }

    pub fn with_keys(mut self, keys: impl IntoIterator<Item = u8>) -> Self {
        self.scripted_keys.extend(keys);
        self
    }

    fn push(&mut self, v: i64) -> Result<(), HostError> {
        if self.data_stack.len() >= MAX_STACK {
            return Err(HostError::Failed);
        }
        self.data_stack.push(v);
        Ok(())
    }

    fn pop(&mut self) -> Result<i64, HostError> {
        self.data_stack.pop().ok_or(HostError::Failed)
    }

    fn align_here(&mut self) {
        let align = CELL_BYTES as usize;
        let rem = self.here % align;
        if rem != 0 {
            self.here += align - rem;
        }
    }

    fn alloc_bytes(&mut self, count: usize) -> Result<usize, HostError> {
        let start = self.here;
        let end = start.checked_add(count).ok_or(HostError::Failed)?;
        if end > self.memory.len() {
            return Err(HostError::Failed);
        }
        self.here = end;
        Ok(start)
    }

    fn format_signed(&self, n: i64) -> String {
        if self.base == 16 {
            format!("{:X}", n as u64)
        } else {
            format!("{n}")
        }
    }

    fn format_unsigned(&self, n: u64) -> String {
        if self.base == 16 {
            format!("{n:X}")
        } else {
            format!("{n}")
        }
    }
}

fn h_push<R, W>(
    s: &mut ForthHostState<R, W>,
    args: &[ValueRef<'_>],
    _rets: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let [ValueRef::I64(v)] = args else {
        return Err(HostError::Failed);
    };
    s.push(*v)?;
    Ok(0)
}

fn h_pop<R, W>(
    s: &mut ForthHostState<R, W>,
    _args: &[ValueRef<'_>],
    rets: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    rets[0] = Value::I64(s.pop()?);
    Ok(0)
}

fn h_dup<R, W>(
    s: &mut ForthHostState<R, W>,
    _: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let v = *s.data_stack.last().ok_or(HostError::Failed)?;
    s.push(v)?;
    Ok(0)
}

fn h_qdup<R, W>(
    s: &mut ForthHostState<R, W>,
    _: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let v = *s.data_stack.last().ok_or(HostError::Failed)?;
    if v != 0 {
        s.push(v)?;
    }
    Ok(0)
}

fn h_drop<R, W>(
    s: &mut ForthHostState<R, W>,
    _: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    s.pop()?;
    Ok(0)
}

fn h_swap<R, W>(
    s: &mut ForthHostState<R, W>,
    _: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let len = s.data_stack.len();
    if len < 2 {
        return Err(HostError::Failed);
    }
    s.data_stack.swap(len - 1, len - 2);
    Ok(0)
}

fn h_over<R, W>(
    s: &mut ForthHostState<R, W>,
    _: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let len = s.data_stack.len();
    if len < 2 {
        return Err(HostError::Failed);
    }
    let v = s.data_stack[len - 2];
    s.push(v)?;
    Ok(0)
}

fn h_rot<R, W>(
    s: &mut ForthHostState<R, W>,
    _: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    // ( a b c -- b c a )
    let len = s.data_stack.len();
    if len < 3 {
        return Err(HostError::Failed);
    }
    let a = s.data_stack[len - 3];
    s.data_stack[len - 3] = s.data_stack[len - 2];
    s.data_stack[len - 2] = s.data_stack[len - 1];
    s.data_stack[len - 1] = a;
    Ok(0)
}

fn h_nip<R, W>(
    s: &mut ForthHostState<R, W>,
    _: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    // ( a b -- b )
    let b = s.pop()?;
    s.pop()?;
    s.push(b)?;
    Ok(0)
}

fn h_tuck<R, W>(
    s: &mut ForthHostState<R, W>,
    _: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    // ( a b -- b a b )
    let b = s.pop()?;
    let a = s.pop()?;
    s.push(b)?;
    s.push(a)?;
    s.push(b)?;
    Ok(0)
}

fn h_pick<R, W>(
    s: &mut ForthHostState<R, W>,
    _: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let n = s.pop()?;
    if n < 0 {
        return Err(HostError::Failed);
    }
    let idx = n as usize;
    let len = s.data_stack.len();
    if idx >= len {
        return Err(HostError::Failed);
    }
    let v = s.data_stack[len - 1 - idx];
    s.push(v)?;
    Ok(0)
}

fn h_2dup<R, W>(
    s: &mut ForthHostState<R, W>,
    _: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let len = s.data_stack.len();
    if len < 2 {
        return Err(HostError::Failed);
    }
    let a = s.data_stack[len - 2];
    let b = s.data_stack[len - 1];
    s.push(a)?;
    s.push(b)?;
    Ok(0)
}

fn h_2drop<R, W>(
    s: &mut ForthHostState<R, W>,
    _: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    s.pop()?;
    s.pop()?;
    Ok(0)
}

fn h_2swap<R, W>(
    s: &mut ForthHostState<R, W>,
    _: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    // ( a b c d -- c d a b )
    let d = s.pop()?;
    let c = s.pop()?;
    let b = s.pop()?;
    let a = s.pop()?;
    s.push(c)?;
    s.push(d)?;
    s.push(a)?;
    s.push(b)?;
    Ok(0)
}

fn h_2over<R, W>(
    s: &mut ForthHostState<R, W>,
    _: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    // ( a b c d -- a b c d a b )
    let len = s.data_stack.len();
    if len < 4 {
        return Err(HostError::Failed);
    }
    let a = s.data_stack[len - 4];
    let b = s.data_stack[len - 3];
    s.push(a)?;
    s.push(b)?;
    Ok(0)
}

fn h_depth<R, W>(
    s: &mut ForthHostState<R, W>,
    _: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let d = s.data_stack.len() as i64;
    s.push(d)?;
    Ok(0)
}

fn h_to_r<R, W>(
    s: &mut ForthHostState<R, W>,
    _: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let v = s.pop()?;
    if s.return_stack.len() >= MAX_STACK {
        return Err(HostError::Failed);
    }
    s.return_stack.push(v);
    Ok(0)
}

fn h_from_r<R, W>(
    s: &mut ForthHostState<R, W>,
    _: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let v = s.return_stack.pop().ok_or(HostError::Failed)?;
    s.push(v)?;
    Ok(0)
}

fn h_r_fetch<R, W>(
    s: &mut ForthHostState<R, W>,
    _: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let v = *s.return_stack.last().ok_or(HostError::Failed)?;
    s.push(v)?;
    Ok(0)
}

fn h_do_push<R, W>(
    s: &mut ForthHostState<R, W>,
    args: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let [ValueRef::I64(limit), ValueRef::I64(start)] = args else {
        return Err(HostError::Failed);
    };
    if s.do_stack.len() >= MAX_STACK {
        return Err(HostError::Failed);
    }
    s.do_stack.push(DoFrame {
        limit: *limit,
        index: *start,
    });
    Ok(0)
}

fn h_do_step<R, W>(
    s: &mut ForthHostState<R, W>,
    args: &[ValueRef<'_>],
    rets: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let [ValueRef::I64(step)] = args else {
        return Err(HostError::Failed);
    };
    let frame = s.do_stack.last_mut().ok_or(HostError::Failed)?;
    let old = frame.index;
    let new = old.wrapping_add(*step);
    let lim = frame.limit;
    // Forth-2012 boundary-crossing check: terminates when moving from
    // `limit - 1` to `limit` (or vice versa for negative step).
    let crossed = if *step >= 0 {
        old.wrapping_sub(lim) < 0 && new.wrapping_sub(lim) >= 0
    } else {
        old.wrapping_sub(lim) >= 0 && new.wrapping_sub(lim) < 0
    };
    if crossed {
        s.do_stack.pop();
        rets[0] = Value::Bool(false);
    } else {
        frame.index = new;
        rets[0] = Value::Bool(true);
    }
    Ok(0)
}

fn h_do_i<R, W>(
    s: &mut ForthHostState<R, W>,
    _: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let v = s.do_stack.last().ok_or(HostError::Failed)?.index;
    s.push(v)?;
    Ok(0)
}

fn h_do_j<R, W>(
    s: &mut ForthHostState<R, W>,
    _: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let len = s.do_stack.len();
    if len < 2 {
        return Err(HostError::Failed);
    }
    let v = s.do_stack[len - 2].index;
    s.push(v)?;
    Ok(0)
}

fn h_do_unloop<R, W>(
    s: &mut ForthHostState<R, W>,
    _: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    s.do_stack.pop().ok_or(HostError::Failed)?;
    Ok(0)
}

fn h_fetch<R, W>(
    s: &mut ForthHostState<R, W>,
    _: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let addr = s.pop()?;
    if addr < 0 {
        return Err(HostError::Failed);
    }
    let a = addr as usize;
    let end = a.checked_add(8).ok_or(HostError::Failed)?;
    if end > s.memory.len() {
        return Err(HostError::Failed);
    }
    let bytes: [u8; 8] = s.memory[a..end].try_into().map_err(|_| HostError::Failed)?;
    s.push(i64::from_le_bytes(bytes))?;
    Ok(0)
}

fn h_store<R, W>(
    s: &mut ForthHostState<R, W>,
    _: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let addr = s.pop()?;
    let val = s.pop()?;
    if addr < 0 {
        return Err(HostError::Failed);
    }
    let a = addr as usize;
    let end = a.checked_add(8).ok_or(HostError::Failed)?;
    if end > s.memory.len() {
        return Err(HostError::Failed);
    }
    s.memory[a..end].copy_from_slice(&val.to_le_bytes());
    Ok(0)
}

fn h_cfetch<R, W>(
    s: &mut ForthHostState<R, W>,
    _: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let addr = s.pop()?;
    if addr < 0 || (addr as usize) >= s.memory.len() {
        return Err(HostError::Failed);
    }
    let b = s.memory[addr as usize];
    s.push(i64::from(b))?;
    Ok(0)
}

fn h_cstore<R, W>(
    s: &mut ForthHostState<R, W>,
    _: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let addr = s.pop()?;
    let val = s.pop()?;
    if addr < 0 || (addr as usize) >= s.memory.len() {
        return Err(HostError::Failed);
    }
    s.memory[addr as usize] = (val & 0xFF) as u8;
    Ok(0)
}

fn h_here<R, W>(
    s: &mut ForthHostState<R, W>,
    _: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let h = s.here as i64;
    s.push(h)?;
    Ok(0)
}

fn h_allot<R, W>(
    s: &mut ForthHostState<R, W>,
    _: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let n = s.pop()?;
    let next = (s.here as i64).checked_add(n).ok_or(HostError::Failed)?;
    if next < 0 || (next as usize) > s.memory.len() {
        return Err(HostError::Failed);
    }
    s.here = next as usize;
    Ok(0)
}

fn h_comma<R, W>(
    s: &mut ForthHostState<R, W>,
    _: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let val = s.pop()?;
    let a = s.alloc_bytes(CELL_BYTES as usize)?;
    s.memory[a..a + 8].copy_from_slice(&val.to_le_bytes());
    Ok(0)
}

fn h_alloc_var<R, W>(
    s: &mut ForthHostState<R, W>,
    _: &[ValueRef<'_>],
    rets: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    s.align_here();
    let addr = s.alloc_bytes(CELL_BYTES as usize)?;
    s.memory[addr..addr + 8].fill(0);
    rets[0] = Value::I64(addr as i64);
    Ok(0)
}

fn h_alloc_str<R, W>(
    s: &mut ForthHostState<R, W>,
    args: &[ValueRef<'_>],
    rets: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let [ValueRef::Str(text)] = args else {
        return Err(HostError::Failed);
    };
    let bytes = text.as_bytes();
    let addr = s.alloc_bytes(bytes.len())?;
    s.memory[addr..addr + bytes.len()].copy_from_slice(bytes);
    rets[0] = Value::I64(addr as i64);
    rets[1] = Value::I64(bytes.len() as i64);
    Ok(0)
}

fn h_dot<R, W: Write>(
    s: &mut ForthHostState<R, W>,
    _: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let v = s.pop()?;
    let out = format!("{} ", s.format_signed(v));
    s.writer
        .write_all(out.as_bytes())
        .map_err(|_| HostError::Failed)?;
    let _ = s.writer.flush();
    Ok(0)
}

fn h_udot<R, W: Write>(
    s: &mut ForthHostState<R, W>,
    _: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let v = s.pop()? as u64;
    let out = format!("{} ", s.format_unsigned(v));
    s.writer
        .write_all(out.as_bytes())
        .map_err(|_| HostError::Failed)?;
    let _ = s.writer.flush();
    Ok(0)
}

fn h_dot_s<R, W: Write>(
    s: &mut ForthHostState<R, W>,
    _: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let mut out = format!("<{}> ", s.data_stack.len());
    for &v in &s.data_stack {
        out.push_str(&s.format_signed(v));
        out.push(' ');
    }
    s.writer
        .write_all(out.as_bytes())
        .map_err(|_| HostError::Failed)?;
    let _ = s.writer.flush();
    Ok(0)
}

fn h_emit<R, W: Write>(
    s: &mut ForthHostState<R, W>,
    _: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let v = s.pop()?;
    let b = (v & 0xFF) as u8;
    s.writer.write_all(&[b]).map_err(|_| HostError::Failed)?;
    let _ = s.writer.flush();
    Ok(0)
}

fn h_cr<R, W: Write>(
    s: &mut ForthHostState<R, W>,
    _: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    s.writer.write_all(b"\n").map_err(|_| HostError::Failed)?;
    let _ = s.writer.flush();
    Ok(0)
}

fn h_print_str<R, W: Write>(
    s: &mut ForthHostState<R, W>,
    args: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let [ValueRef::Str(text)] = args else {
        return Err(HostError::Failed);
    };
    s.writer
        .write_all(text.as_bytes())
        .map_err(|_| HostError::Failed)?;
    let _ = s.writer.flush();
    Ok(0)
}

fn h_type<R, W: Write>(
    s: &mut ForthHostState<R, W>,
    _: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let len = s.pop()?;
    let addr = s.pop()?;
    if addr < 0 || len < 0 {
        return Err(HostError::Failed);
    }
    let a = addr as usize;
    let end = a.checked_add(len as usize).ok_or(HostError::Failed)?;
    if end > s.memory.len() {
        return Err(HostError::Failed);
    }
    s.writer
        .write_all(&s.memory[a..end])
        .map_err(|_| HostError::Failed)?;
    let _ = s.writer.flush();
    Ok(0)
}

fn h_key<R: Read, W>(
    s: &mut ForthHostState<R, W>,
    _: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    if let Some(b) = s.scripted_keys.pop_front() {
        s.push(i64::from(b))?;
        return Ok(0);
    }
    let mut buf = [0u8; 1];
    let n = s.reader.read(&mut buf).map_err(|_| HostError::Failed)?;
    if n == 0 {
        return Err(HostError::Failed);
    }
    s.push(i64::from(buf[0]))?;
    Ok(0)
}

fn h_set_base<R, W>(
    s: &mut ForthHostState<R, W>,
    args: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let [ValueRef::I64(b)] = args else {
        return Err(HostError::Failed);
    };
    s.base = (*b).clamp(2, 36) as u32;
    Ok(0)
}

fn h_abort<R, W>(
    s: &mut ForthHostState<R, W>,
    _: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    s.data_stack.clear();
    s.return_stack.clear();
    s.do_stack.clear();
    Ok(0)
}

/// Build the `HostFunctions` registry for Forth-2012 tapes.
pub fn build_host_functions<R: Read + 'static, W: Write + 'static>()
-> HostFunctions<ForthHostState<R, W>> {
    let mut f = HostFunctions::new();
    let void_sig = || HostSig {
        args: vec![],
        rets: vec![],
    };
    let one_i64 = || HostSig {
        args: vec![ValueType::I64],
        rets: vec![],
    };
    f.register(SYM_PUSH, one_i64(), h_push).expect("push");
    f.register(
        SYM_POP,
        HostSig {
            args: vec![],
            rets: vec![ValueType::I64],
        },
        h_pop,
    )
    .expect("pop");
    f.register(SYM_DUP, void_sig(), h_dup).expect("dup");
    f.register(SYM_QDUP, void_sig(), h_qdup).expect("qdup");
    f.register(SYM_DROP, void_sig(), h_drop).expect("drop");
    f.register(SYM_SWAP, void_sig(), h_swap).expect("swap");
    f.register(SYM_OVER, void_sig(), h_over).expect("over");
    f.register(SYM_ROT, void_sig(), h_rot).expect("rot");
    f.register(SYM_NIP, void_sig(), h_nip).expect("nip");
    f.register(SYM_TUCK, void_sig(), h_tuck).expect("tuck");
    f.register(SYM_PICK, void_sig(), h_pick).expect("pick");
    f.register(SYM_2DUP, void_sig(), h_2dup).expect("2dup");
    f.register(SYM_2DROP, void_sig(), h_2drop).expect("2drop");
    f.register(SYM_2SWAP, void_sig(), h_2swap).expect("2swap");
    f.register(SYM_2OVER, void_sig(), h_2over).expect("2over");
    f.register(SYM_DEPTH, void_sig(), h_depth).expect("depth");
    f.register(SYM_TO_R, void_sig(), h_to_r).expect("to_r");
    f.register(SYM_FROM_R, void_sig(), h_from_r).expect("from_r");
    f.register(SYM_R_FETCH, void_sig(), h_r_fetch)
        .expect("r_fetch");
    f.register(
        SYM_DO_PUSH,
        HostSig {
            args: vec![ValueType::I64, ValueType::I64],
            rets: vec![],
        },
        h_do_push,
    )
    .expect("do_push");
    f.register(
        SYM_DO_STEP,
        HostSig {
            args: vec![ValueType::I64],
            rets: vec![ValueType::Bool],
        },
        h_do_step,
    )
    .expect("do_step");
    f.register(SYM_DO_I, void_sig(), h_do_i).expect("do_i");
    f.register(SYM_DO_J, void_sig(), h_do_j).expect("do_j");
    f.register(SYM_DO_UNLOOP, void_sig(), h_do_unloop)
        .expect("do_unloop");
    f.register(SYM_FETCH, void_sig(), h_fetch).expect("fetch");
    f.register(SYM_STORE, void_sig(), h_store).expect("store");
    f.register(SYM_CFETCH, void_sig(), h_cfetch)
        .expect("cfetch");
    f.register(SYM_CSTORE, void_sig(), h_cstore)
        .expect("cstore");
    f.register(SYM_HERE, void_sig(), h_here).expect("here");
    f.register(SYM_ALLOT, void_sig(), h_allot).expect("allot");
    f.register(SYM_COMMA, void_sig(), h_comma).expect("comma");
    f.register(
        SYM_ALLOC_VAR,
        HostSig {
            args: vec![],
            rets: vec![ValueType::I64],
        },
        h_alloc_var,
    )
    .expect("alloc_var");
    f.register(
        SYM_ALLOC_STR,
        HostSig {
            args: vec![ValueType::Str],
            rets: vec![ValueType::I64, ValueType::I64],
        },
        h_alloc_str,
    )
    .expect("alloc_str");
    f.register(SYM_DOT, void_sig(), h_dot).expect("dot");
    f.register(SYM_UDOT, void_sig(), h_udot).expect("udot");
    f.register(SYM_DOT_S, void_sig(), h_dot_s).expect("dot_s");
    f.register(SYM_EMIT, void_sig(), h_emit).expect("emit");
    f.register(SYM_CR, void_sig(), h_cr).expect("cr");
    f.register(
        SYM_PRINT_STR,
        HostSig {
            args: vec![ValueType::Str],
            rets: vec![],
        },
        h_print_str,
    )
    .expect("print_str");
    f.register(SYM_TYPE, void_sig(), h_type).expect("type");
    f.register(SYM_KEY, void_sig(), h_key).expect("key");
    f.register(SYM_SET_BASE, one_i64(), h_set_base)
        .expect("set_base");
    f.register(SYM_ABORT, void_sig(), h_abort).expect("abort");
    f
}

/// Run a compiled Forth tape starting at `entry` (`main`).
pub fn run_compiled<R: Read + 'static, W: Write + 'static>(
    compiled: &CompiledForth,
    entry: FuncId,
    state: ForthHostState<R, W>,
    limits: Limits,
) -> Result<Vm<execution_tape::host_binding::BoundHost<ForthHostState<R, W>>>, TrapInfo> {
    let funcs = build_host_functions::<R, W>();
    let verified = Arc::new(compiled.verified.clone());
    let bindings = funcs
        .bind(&verified)
        .expect("Forth host signatures match");
    let mut vm = Vm::new(bindings.with_state(state), limits);
    let unit = vm.install(verified).expect("install verified Forth unit");
    vm.run(FuncRef::new(unit, entry), &[], TraceMask::NONE, None)?;
    Ok(vm)
}

/// Convenience helper: parse, compile, and run Forth source in memory,
/// returning `(stdout, final_data_stack)`.
pub fn run_source_captured(
    source: &str,
    keys: impl IntoIterator<Item = u8>,
) -> Result<(String, Vec<i64>), Box<dyn std::error::Error>> {
    let parsed = crate::parser::parse_program(source)?;
    let (compiled, entry) = crate::compiler::compile_program("inline.fs", source, &parsed)?;
    let state = ForthHostState::new(io::empty(), Vec::<u8>::new()).with_keys(keys);
    let limits = Limits {
        fuel: 1_000_000,
        ..Limits::default()
    };
    let vm = run_compiled(&compiled, entry, state, limits)?;
    let out = String::from_utf8(vm.host().state().writer.clone())?;
    let stack = vm.host().state().data_stack.clone();
    Ok((out, stack))
}
