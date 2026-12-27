//! Pluggable JavaScript host bundle bridge for C89 tapes running in WASM.
//!
//! A loaded JS host bundle receives a [`TapeHostContext`] (`ctx`) exposing linear
//! C memory reads/writes, heap allocation, and stdout printing, plus the
//! external symbol name and regular JS `number` arguments. Returning a JS
//! `number` answers the `host_call`; returning `undefined` / `null` tells the
//! VM the symbol is unbound (`HostError::UnknownSymbol`).

use execution_tape::host::HostError;
use std::cell::Cell;
use std::io::{self, Write};
use std::rc::Rc;
use tiny_c::runtime::{CHostState, DynamicCHost, ExternalHostFn};
use wasm_bindgen::prelude::*;

type WasmCState = CHostState<io::Empty, Vec<u8>>;

/// Scoped handle passed to JS host bundle functions during a `host_call` or
/// bundle `init(ctx)`. Automatically invalidated as soon as the synchronous JS
/// callback returns.
#[wasm_bindgen]
pub struct TapeHostContext {
    ptr: Rc<Cell<*mut WasmCState>>,
}

impl TapeHostContext {
    fn state(&self) -> Result<&WasmCState, JsValue> {
        let p = self.ptr.get();
        // SAFETY: `ptr` is non-null exclusively during the synchronous JS call
        // that borrows `&mut WasmCState`, and is reset to null immediately after.
        unsafe { p.as_ref() }
            .ok_or_else(|| JsValue::from_str("TapeHostContext is no longer active"))
    }

    fn state_mut(&mut self) -> Result<&mut WasmCState, JsValue> {
        let p = self.ptr.get();
        // SAFETY: exclusive `&mut WasmCState` held for the duration of the call.
        unsafe { p.as_mut() }
            .ok_or_else(|| JsValue::from_str("TapeHostContext is no longer active"))
    }
}

#[wasm_bindgen]
impl TapeHostContext {
    /// Allocate `bytes` from the tape's C heap (returns address or `0` on OOM).
    pub fn alloc(&mut self, bytes: u32) -> Result<f64, JsValue> {
        Ok(self.state_mut()?.alloc(bytes as usize) as f64)
    }

    /// Append text to the tape's stdout output stream.
    pub fn print(&mut self, text: &str) -> Result<(), JsValue> {
        self.state_mut()?
            .writer
            .write_all(text.as_bytes())
            .map_err(|e| JsValue::from_str(&e.to_string()))
    }

    pub fn read_u8(&self, addr: f64) -> Result<u8, JsValue> {
        self.state()?
            .read_u8(addr as i64)
            .ok_or_else(|| JsValue::from_str("memory read out of bounds"))
    }

    pub fn read_i16(&self, addr: f64) -> Result<i16, JsValue> {
        self.state()?
            .read_i16(addr as i64)
            .ok_or_else(|| JsValue::from_str("memory read out of bounds"))
    }

    pub fn read_i32(&self, addr: f64) -> Result<i32, JsValue> {
        self.state()?
            .read_i32(addr as i64)
            .ok_or_else(|| JsValue::from_str("memory read out of bounds"))
    }

    pub fn read_i64(&self, addr: f64) -> Result<f64, JsValue> {
        self.state()?
            .read_i64(addr as i64)
            .map(|v| v as f64)
            .ok_or_else(|| JsValue::from_str("memory read out of bounds"))
    }

    pub fn write_u8(&mut self, addr: f64, val: u8) -> Result<(), JsValue> {
        if self.state_mut()?.write_u8(addr as i64, val) {
            Ok(())
        } else {
            Err(JsValue::from_str("memory write out of bounds"))
        }
    }

    pub fn write_i16(&mut self, addr: f64, val: i16) -> Result<(), JsValue> {
        if self.state_mut()?.write_i16(addr as i64, val) {
            Ok(())
        } else {
            Err(JsValue::from_str("memory write out of bounds"))
        }
    }

    pub fn write_i32(&mut self, addr: f64, val: i32) -> Result<(), JsValue> {
        if self.state_mut()?.write_i32(addr as i64, val) {
            Ok(())
        } else {
            Err(JsValue::from_str("memory write out of bounds"))
        }
    }

    pub fn write_i64(&mut self, addr: f64, val: f64) -> Result<(), JsValue> {
        if self.state_mut()?.write_i64(addr as i64, val as i64) {
            Ok(())
        } else {
            Err(JsValue::from_str("memory write out of bounds"))
        }
    }

    pub fn read_cstring(&self, addr: f64) -> Result<String, JsValue> {
        self.state()?
            .read_cstring(addr as i64)
            .ok_or_else(|| JsValue::from_str("cstring read out of bounds"))
    }

    pub fn write_cstring(&mut self, addr: f64, text: &str) -> Result<(), JsValue> {
        if self.state_mut()?.write_cstring(addr as i64, text) {
            Ok(())
        } else {
            Err(JsValue::from_str("cstring write out of bounds"))
        }
    }

    /// Current size of the linear C memory in bytes.
    pub fn memory_size(&self) -> Result<u32, JsValue> {
        Ok(self.state()?.memory.len() as u32)
    }
}

/// Build a [`DynamicCHost`] optionally backed by JS bundle `init` and `dispatch`
/// callbacks.
///
/// - `js_init`: `(ctx: TapeHostContext) => void`
/// - `js_dispatch`: `(ctx: TapeHostContext, symbol: string, args: number[]) => number | undefined`
pub fn make_dynamic_host(
    mut state: WasmCState,
    js_init: Option<js_sys::Function>,
    js_dispatch: Option<js_sys::Function>,
) -> Result<DynamicCHost<io::Empty, Vec<u8>>, String> {
    if let Some(init_fn) = js_init {
        let slot = Rc::new(Cell::new(&mut state as *mut WasmCState));
        let js_ctx = JsValue::from(TapeHostContext {
            ptr: Rc::clone(&slot),
        });
        let res = init_fn.call1(&JsValue::NULL, &js_ctx);
        slot.set(std::ptr::null_mut());
        if let Err(err) = res {
            return Err(format!("host init() threw: {err:?}"));
        }
    }

    let mut host = DynamicCHost::new(state);
    if let Some(dispatch) = js_dispatch {
        let handler: ExternalHostFn<io::Empty, Vec<u8>> = Box::new(move |st, sym, args| {
            let js_args = js_sys::Array::new_with_length(args.len() as u32);
            for (i, &v) in args.iter().enumerate() {
                js_args.set(i as u32, JsValue::from_f64(v as f64));
            }
            let slot = Rc::new(Cell::new(st as *mut WasmCState));
            let js_ctx = JsValue::from(TapeHostContext {
                ptr: Rc::clone(&slot),
            });
            let js_sym = JsValue::from_str(sym);
            let res = dispatch.call3(&JsValue::NULL, &js_ctx, &js_sym, &js_args);
            slot.set(std::ptr::null_mut());
            match res {
                Ok(val) => {
                    if val.is_undefined() || val.is_null() {
                        Ok(None)
                    } else if let Some(n) = val.as_f64() {
                        Ok(Some(n as i64))
                    } else if let Some(b) = val.as_bool() {
                        Ok(Some(i64::from(b)))
                    } else {
                        Err(HostError::Failed)
                    }
                }
                Err(_) => Err(HostError::Failed),
            }
        });
        host = host.with_external(handler);
    }
    Ok(host)
}
