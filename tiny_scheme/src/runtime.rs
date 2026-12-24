//! Host heap, lexical environment frames, and R7RS-small standard primitives for
//! executing compiled `tiny_scheme` tapes on `execution_tape::vm::Vm`.

use crate::compiler::{
    CompiledScheme, DISPATCH_APPLY_BUILTIN, DISPATCH_PRIMITIVE, SYM_APPEND2, SYM_BYTEVEC_FROM_LIST,
    SYM_CALL_DISPATCH, SYM_CHAR, SYM_CONS, SYM_ENV_BIND_PARAMS, SYM_ENV_DEFINE, SYM_ENV_LOOKUP,
    SYM_ENV_NEW, SYM_ENV_SET, SYM_FLOAT, SYM_INT, SYM_INTERN, SYM_LIST_TO_VEC, SYM_MAKE_CLOSURE,
    SYM_PRIM_APPLY, SYM_STR, SYM_UNPACK_APPLY, VAL_FALSE, VAL_NIL, VAL_TRUE, VAL_VOID,
};
use execution_tape::host::{HostContext, HostError, HostSig, ValueRef};
use execution_tape::host_binding::HostFunctions;
use execution_tape::program::ValueType;
use execution_tape::trace::TraceMask;
use execution_tape::value::{FuncId, FuncRef, Value};
use execution_tape::vm::{Limits, TrapInfo, Vm};
use std::collections::HashMap;
use std::io::Write;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub enum SchemeVal {
    Nil,
    Bool(bool),
    Char(char),
    Void,
    Int(i64),
    Float(f64),
    Str(String),
    Symbol(String),
    Pair(i64, i64),
    Vector(Vec<i64>),
    Bytevector(Vec<u8>),
    Values(Vec<i64>),
    Promise { done: bool, val: i64 },
    Record { tag: i64, fields: Vec<i64> },
    Closure { func_id: i64, env: i64 },
    Primitive(i64),
    ApplyBuiltin,
}

#[derive(Debug, Clone)]
struct EnvFrame {
    parent: Option<usize>,
    bindings: HashMap<i64, i64>,
}

const P_ADD: i64 = 1;
const P_SUB: i64 = 2;
const P_MUL: i64 = 3;
const P_DIV: i64 = 4;
const P_QUOTIENT: i64 = 5;
const P_REMAINDER: i64 = 6;
const P_MODULO: i64 = 7;
const P_NUM_EQ: i64 = 8;
const P_LT: i64 = 9;
const P_GT: i64 = 10;
const P_LE: i64 = 11;
const P_GE: i64 = 12;
const P_ZERO: i64 = 13;
const P_POS: i64 = 14;
const P_NEG: i64 = 15;
const P_EVEN: i64 = 16;
const P_ODD: i64 = 17;
const P_ABS: i64 = 18;
const P_MIN: i64 = 19;
const P_MAX: i64 = 20;
const P_NOT: i64 = 21;
const P_BOOL_P: i64 = 22;
const P_NULL_P: i64 = 23;
const P_PAIR_P: i64 = 24;
const P_LIST_P: i64 = 25;
const P_NUM_P: i64 = 26;
const P_INT_P: i64 = 27;
const P_REAL_P: i64 = 28;
const P_STR_P: i64 = 29;
const P_SYM_P: i64 = 30;
const P_VEC_P: i64 = 31;
const P_PROC_P: i64 = 32;
const P_EQ: i64 = 33;
const P_EQV: i64 = 34;
const P_EQUAL: i64 = 35;
const P_CONS: i64 = 36;
const P_CAR: i64 = 37;
const P_CDR: i64 = 38;
const P_SET_CAR: i64 = 39;
const P_SET_CDR: i64 = 40;
const P_CAAR: i64 = 41;
const P_CADR: i64 = 42;
const P_CDAR: i64 = 43;
const P_CDDR: i64 = 44;
const P_CADDR: i64 = 45;
const P_LIST: i64 = 46;
const P_LENGTH: i64 = 47;
const P_APPEND: i64 = 48;
const P_REVERSE: i64 = 49;
const P_LIST_REF: i64 = 50;
const P_LIST_TAIL: i64 = 51;
const P_ASSOC: i64 = 52;
const P_MEMBER: i64 = 53;
const P_VECTOR: i64 = 54;
const P_MAKE_VECTOR: i64 = 55;
const P_VEC_LEN: i64 = 56;
const P_VEC_REF: i64 = 57;
const P_VEC_SET: i64 = 58;
const P_VEC_TO_LIST: i64 = 59;
const P_LIST_TO_VEC: i64 = 60;
const P_STR_LEN: i64 = 61;
const P_STR_APPEND: i64 = 62;
const P_NUM_TO_STR: i64 = 63;
const P_STR_TO_NUM: i64 = 64;
const P_SYM_TO_STR: i64 = 65;
const P_STR_TO_SYM: i64 = 66;
const P_DISPLAY: i64 = 67;
const P_WRITE: i64 = 68;
const P_NEWLINE: i64 = 69;
const P_BOOL_EQ: i64 = 70;
const P_SYM_EQ: i64 = 71;
const P_STR_EQ: i64 = 72;
const P_STR_CI_EQ: i64 = 73;
const P_MEMQ: i64 = 74;
const P_MEMV: i64 = 75;
const P_ASSQ: i64 = 76;
const P_ASSV: i64 = 77;
const P_MAKE_LIST: i64 = 78;
const P_LIST_SET: i64 = 79;
const P_LIST_COPY: i64 = 80;
const P_EXACT_P: i64 = 81;
const P_INEXACT_P: i64 = 82;
const P_EXACT: i64 = 83;
const P_INEXACT: i64 = 84;
const P_FLOOR: i64 = 85;
const P_CEILING: i64 = 86;
const P_TRUNCATE: i64 = 87;
const P_ROUND: i64 = 88;
const P_SQRT: i64 = 89;
const P_EXPT: i64 = 90;
const P_GCD: i64 = 91;
const P_LCM: i64 = 92;
const P_VEC_COPY: i64 = 93;
const P_VEC_COPY_BANG: i64 = 94;
const P_VEC_FILL: i64 = 95;
const P_VEC_APPEND: i64 = 96;
const P_VALUES: i64 = 97;
const P_STRING_COPY: i64 = 98;
const P_SUBSTRING: i64 = 99;
// 6.6 Characters
const P_CHAR_P: i64 = 100;
const P_CHAR_EQ: i64 = 101;
const P_CHAR_LT: i64 = 102;
const P_CHAR_GT: i64 = 103;
const P_CHAR_LE: i64 = 104;
const P_CHAR_GE: i64 = 105;
const P_CHAR_CI_EQ: i64 = 106;
const P_CHAR_CI_LT: i64 = 107;
const P_CHAR_CI_GT: i64 = 108;
const P_CHAR_CI_LE: i64 = 109;
const P_CHAR_CI_GE: i64 = 110;
const P_CHAR_ALPHA_P: i64 = 111;
const P_CHAR_NUM_P: i64 = 112;
const P_CHAR_WS_P: i64 = 113;
const P_CHAR_UPPER_P: i64 = 114;
const P_CHAR_LOWER_P: i64 = 115;
const P_DIGIT_VALUE: i64 = 116;
const P_CHAR_TO_INT: i64 = 117;
const P_INT_TO_CHAR: i64 = 118;
const P_CHAR_UPCASE: i64 = 119;
const P_CHAR_DOWNCASE: i64 = 120;
const P_CHAR_FOLDCASE: i64 = 121;
// 6.7 Strings (remaining)
const P_MAKE_STRING: i64 = 122;
const P_STRING: i64 = 123;
const P_STRING_REF: i64 = 124;
const P_STRING_SET: i64 = 125;
const P_STR_LT: i64 = 126;
const P_STR_GT: i64 = 127;
const P_STR_LE: i64 = 128;
const P_STR_GE: i64 = 129;
const P_STR_CI_LT: i64 = 130;
const P_STR_CI_GT: i64 = 131;
const P_STR_CI_LE: i64 = 132;
const P_STR_CI_GE: i64 = 133;
const P_STR_UPCASE: i64 = 134;
const P_STR_DOWNCASE: i64 = 135;
const P_STR_FOLDCASE: i64 = 136;
const P_STR_TO_LIST: i64 = 137;
const P_LIST_TO_STR: i64 = 138;
const P_STR_FILL: i64 = 139;
const P_STR_COPY_BANG: i64 = 140;
const P_STR_TO_VEC: i64 = 141;
const P_VEC_TO_STR: i64 = 142;
// 6.9 Bytevectors
const P_BV_P: i64 = 143;
const P_MAKE_BV: i64 = 144;
const P_BV: i64 = 145;
const P_BV_LEN: i64 = 146;
const P_BV_REF: i64 = 147;
const P_BV_SET: i64 = 148;
const P_BV_COPY: i64 = 149;
const P_BV_COPY_BANG: i64 = 150;
const P_BV_APPEND: i64 = 151;
const P_UTF8_TO_STR: i64 = 152;
const P_STR_TO_UTF8: i64 = 153;
// 6.2 Extra math
const P_SQUARE: i64 = 154;
const P_EXP: i64 = 155;
const P_LOG: i64 = 156;
const P_SIN: i64 = 157;
const P_COS: i64 = 158;
const P_TAN: i64 = 159;
const P_ASIN: i64 = 160;
const P_ACOS: i64 = 161;
const P_ATAN: i64 = 162;
const P_UNPACK_VALUES: i64 = 163;
const P_MAKE_PROMISE_BOX: i64 = 164;
const P_PROMISE_P: i64 = 165;
const P_PROMISE_DONE_P: i64 = 166;
const P_PROMISE_VAL: i64 = 167;
const P_PROMISE_SET: i64 = 168;
const P_MAKE_RECORD: i64 = 169;
const P_RECORD_P: i64 = 170;
const P_RECORD_REF: i64 = 171;
const P_RECORD_SET: i64 = 172;
const P_ERROR: i64 = 173;

const STANDARD_PRIMITIVES: &[(&str, i64)] = &[
    ("+", P_ADD),
    ("-", P_SUB),
    ("*", P_MUL),
    ("/", P_DIV),
    ("quotient", P_QUOTIENT),
    ("remainder", P_REMAINDER),
    ("modulo", P_MODULO),
    ("=", P_NUM_EQ),
    ("<", P_LT),
    (">", P_GT),
    ("<=", P_LE),
    (">=", P_GE),
    ("zero?", P_ZERO),
    ("positive?", P_POS),
    ("negative?", P_NEG),
    ("even?", P_EVEN),
    ("odd?", P_ODD),
    ("abs", P_ABS),
    ("min", P_MIN),
    ("max", P_MAX),
    ("not", P_NOT),
    ("boolean?", P_BOOL_P),
    ("null?", P_NULL_P),
    ("pair?", P_PAIR_P),
    ("list?", P_LIST_P),
    ("number?", P_NUM_P),
    ("integer?", P_INT_P),
    ("real?", P_REAL_P),
    ("string?", P_STR_P),
    ("symbol?", P_SYM_P),
    ("vector?", P_VEC_P),
    ("procedure?", P_PROC_P),
    ("eq?", P_EQ),
    ("eqv?", P_EQV),
    ("equal?", P_EQUAL),
    ("cons", P_CONS),
    ("car", P_CAR),
    ("cdr", P_CDR),
    ("set-car!", P_SET_CAR),
    ("set-cdr!", P_SET_CDR),
    ("caar", P_CAAR),
    ("cadr", P_CADR),
    ("cdar", P_CDAR),
    ("cddr", P_CDDR),
    ("caddr", P_CADDR),
    ("list", P_LIST),
    ("length", P_LENGTH),
    ("append", P_APPEND),
    ("reverse", P_REVERSE),
    ("list-ref", P_LIST_REF),
    ("list-tail", P_LIST_TAIL),
    ("__assoc2", P_ASSOC),
    ("__member2", P_MEMBER),
    ("vector", P_VECTOR),
    ("make-vector", P_MAKE_VECTOR),
    ("vector-length", P_VEC_LEN),
    ("vector-ref", P_VEC_REF),
    ("vector-set!", P_VEC_SET),
    ("vector->list", P_VEC_TO_LIST),
    ("list->vector", P_LIST_TO_VEC),
    ("string-length", P_STR_LEN),
    ("string-append", P_STR_APPEND),
    ("number->string", P_NUM_TO_STR),
    ("string->number", P_STR_TO_NUM),
    ("symbol->string", P_SYM_TO_STR),
    ("string->symbol", P_STR_TO_SYM),
    ("display", P_DISPLAY),
    ("write", P_WRITE),
    ("newline", P_NEWLINE),
    ("boolean=?", P_BOOL_EQ),
    ("symbol=?", P_SYM_EQ),
    ("string=?", P_STR_EQ),
    ("string-ci=?", P_STR_CI_EQ),
    ("memq", P_MEMQ),
    ("memv", P_MEMV),
    ("assq", P_ASSQ),
    ("assv", P_ASSV),
    ("make-list", P_MAKE_LIST),
    ("list-set!", P_LIST_SET),
    ("list-copy", P_LIST_COPY),
    ("exact?", P_EXACT_P),
    ("inexact?", P_INEXACT_P),
    ("exact", P_EXACT),
    ("inexact", P_INEXACT),
    ("floor", P_FLOOR),
    ("ceiling", P_CEILING),
    ("truncate", P_TRUNCATE),
    ("round", P_ROUND),
    ("sqrt", P_SQRT),
    ("expt", P_EXPT),
    ("gcd", P_GCD),
    ("lcm", P_LCM),
    ("vector-copy", P_VEC_COPY),
    ("vector-copy!", P_VEC_COPY_BANG),
    ("vector-fill!", P_VEC_FILL),
    ("vector-append", P_VEC_APPEND),
    ("values", P_VALUES),
    ("string-copy", P_STRING_COPY),
    ("substring", P_SUBSTRING),
    ("char?", P_CHAR_P),
    ("char=?", P_CHAR_EQ),
    ("char<?", P_CHAR_LT),
    ("char>?", P_CHAR_GT),
    ("char<=?", P_CHAR_LE),
    ("char>=?", P_CHAR_GE),
    ("char-ci=?", P_CHAR_CI_EQ),
    ("char-ci<?", P_CHAR_CI_LT),
    ("char-ci>?", P_CHAR_CI_GT),
    ("char-ci<=?", P_CHAR_CI_LE),
    ("char-ci>=?", P_CHAR_CI_GE),
    ("char-alphabetic?", P_CHAR_ALPHA_P),
    ("char-numeric?", P_CHAR_NUM_P),
    ("char-whitespace?", P_CHAR_WS_P),
    ("char-upper-case?", P_CHAR_UPPER_P),
    ("char-lower-case?", P_CHAR_LOWER_P),
    ("digit-value", P_DIGIT_VALUE),
    ("char->integer", P_CHAR_TO_INT),
    ("integer->char", P_INT_TO_CHAR),
    ("char-upcase", P_CHAR_UPCASE),
    ("char-downcase", P_CHAR_DOWNCASE),
    ("char-foldcase", P_CHAR_FOLDCASE),
    ("make-string", P_MAKE_STRING),
    ("string", P_STRING),
    ("string-ref", P_STRING_REF),
    ("string-set!", P_STRING_SET),
    ("string<?", P_STR_LT),
    ("string>?", P_STR_GT),
    ("string<=?", P_STR_LE),
    ("string>=?", P_STR_GE),
    ("string-ci<?", P_STR_CI_LT),
    ("string-ci>?", P_STR_CI_GT),
    ("string-ci<=?", P_STR_CI_LE),
    ("string-ci>=?", P_STR_CI_GE),
    ("string-upcase", P_STR_UPCASE),
    ("string-downcase", P_STR_DOWNCASE),
    ("string-foldcase", P_STR_FOLDCASE),
    ("string->list", P_STR_TO_LIST),
    ("list->string", P_LIST_TO_STR),
    ("string-fill!", P_STR_FILL),
    ("string-copy!", P_STR_COPY_BANG),
    ("string->vector", P_STR_TO_VEC),
    ("vector->string", P_VEC_TO_STR),
    ("bytevector?", P_BV_P),
    ("make-bytevector", P_MAKE_BV),
    ("bytevector", P_BV),
    ("bytevector-length", P_BV_LEN),
    ("bytevector-u8-ref", P_BV_REF),
    ("bytevector-u8-set!", P_BV_SET),
    ("bytevector-copy", P_BV_COPY),
    ("bytevector-copy!", P_BV_COPY_BANG),
    ("bytevector-append", P_BV_APPEND),
    ("utf8->string", P_UTF8_TO_STR),
    ("string->utf8", P_STR_TO_UTF8),
    ("square", P_SQUARE),
    ("exp", P_EXP),
    ("log", P_LOG),
    ("sin", P_SIN),
    ("cos", P_COS),
    ("tan", P_TAN),
    ("asin", P_ASIN),
    ("acos", P_ACOS),
    ("atan", P_ATAN),
    ("__unpack-values", P_UNPACK_VALUES),
    ("__make-promise-box", P_MAKE_PROMISE_BOX),
    ("promise?", P_PROMISE_P),
    ("__promise-done?", P_PROMISE_DONE_P),
    ("__promise-val", P_PROMISE_VAL),
    ("__promise-set!", P_PROMISE_SET),
    ("__make-record", P_MAKE_RECORD),
    ("__record-is?", P_RECORD_P),
    ("__record-ref", P_RECORD_REF),
    ("__record-set!", P_RECORD_SET),
    ("error", P_ERROR),
];

/// Mutable heap, lexical environment arena, and output stream for a Scheme run.
pub struct SchemeHostState<W> {
    pub writer: W,
    heap: Vec<SchemeVal>,
    symbols: HashMap<String, i64>,
    envs: Vec<EnvFrame>,
}

impl<W> SchemeHostState<W> {
    pub fn new(writer: W) -> Self {
        Self {
            writer,
            heap: vec![
                SchemeVal::Nil,
                SchemeVal::Bool(false),
                SchemeVal::Bool(true),
                SchemeVal::Void,
            ],
            symbols: HashMap::new(),
            envs: Vec::new(),
        }
    }

    pub fn alloc(&mut self, val: SchemeVal) -> i64 {
        let id = self.heap.len() as i64;
        self.heap.push(val);
        id
    }

    pub fn intern(&mut self, name: &str) -> i64 {
        if let Some(&h) = self.symbols.get(name) {
            return h;
        }
        let h = self.alloc(SchemeVal::Symbol(name.to_string()));
        self.symbols.insert(name.to_string(), h);
        h
    }

    pub fn get(&self, h: i64) -> Result<&SchemeVal, HostError> {
        if h < 0 {
            unreachable!("arena handles are non-negative");
        }
        self.heap.get(h as usize).ok_or(HostError::Failed)
    }

    fn new_root_env(&mut self) -> i64 {
        let mut bindings = HashMap::new();
        for &(name, pid) in STANDARD_PRIMITIVES {
            let sym = self.intern(name);
            let pval = self.alloc(SchemeVal::Primitive(pid));
            bindings.insert(sym, pval);
        }
        let apply_sym = self.intern("apply");
        let apply_val = self.alloc(SchemeVal::ApplyBuiltin);
        bindings.insert(apply_sym, apply_val);

        let idx = self.envs.len();
        self.envs.push(EnvFrame {
            parent: None,
            bindings,
        });
        idx as i64
    }

    pub fn format_val(&self, h: i64, quoted: bool) -> String {
        match self.heap.get(h as usize) {
            None => unreachable!("valid arena handle"),
            Some(SchemeVal::Nil) => "()".into(),
            Some(SchemeVal::Bool(true)) => "#t".into(),
            Some(SchemeVal::Bool(false)) => "#f".into(),
            Some(SchemeVal::Char(ch)) => {
                if quoted {
                    format!("#\\{ch}")
                } else {
                    ch.to_string()
                }
            }
            Some(SchemeVal::Bytevector(bytes)) => {
                let parts: Vec<String> = bytes.iter().map(u8::to_string).collect();
                format!("#u8({})", parts.join(" "))
            }
            Some(SchemeVal::Values(vals)) => {
                let parts: Vec<String> = vals.iter().map(|&v| self.format_val(v, quoted)).collect();
                format!("#<values:{}>", parts.join(" "))
            }
            Some(SchemeVal::Promise { .. }) => "#<promise>".into(),
            Some(SchemeVal::Record { tag, .. }) => format!("#<record:{tag}>"),
            Some(SchemeVal::Void) => "#<void>".into(),
            Some(SchemeVal::Int(n)) => n.to_string(),
            Some(SchemeVal::Float(f)) => {
                let s = format!("{f}");
                if s.contains('.') || s.contains('e') || s.contains('E') {
                    s
                } else {
                    format!("{s}.0")
                }
            }
            Some(SchemeVal::Str(s)) => {
                if quoted {
                    format!("{s:?}")
                } else {
                    s.clone()
                }
            }
            Some(SchemeVal::Symbol(s)) => s.clone(),
            Some(SchemeVal::Closure { func_id, .. }) => format!("#<procedure:{func_id}>"),
            Some(SchemeVal::Primitive(pid)) => format!("#<primitive:{pid}>"),
            Some(SchemeVal::ApplyBuiltin) => "#<primitive:apply>".into(),
            Some(SchemeVal::Vector(elems)) => {
                let parts: Vec<String> = elems.iter().map(|&e| self.format_val(e, true)).collect();
                format!("#({})", parts.join(" "))
            }
            Some(SchemeVal::Pair(car, cdr)) => {
                let mut out = format!("({}", self.format_val(*car, quoted));
                let mut cur = *cdr;
                loop {
                    match self.heap.get(cur as usize) {
                        Some(SchemeVal::Nil) => {
                            out.push(')');
                            return out;
                        }
                        Some(SchemeVal::Pair(a, d)) => {
                            out.push(' ');
                            out.push_str(&self.format_val(*a, quoted));
                            cur = *d;
                        }
                        _ => {
                            out.push_str(" . ");
                            out.push_str(&self.format_val(cur, quoted));
                            out.push(')');
                            return out;
                        }
                    }
                }
            }
        }
    }

    fn unpack_list(&self, mut list: i64) -> Result<Vec<i64>, HostError> {
        let mut out = Vec::new();
        loop {
            match self.get(list)? {
                SchemeVal::Nil => return Ok(out),
                SchemeVal::Pair(a, d) => {
                    out.push(*a);
                    list = *d;
                }
                _ => return Err(HostError::Failed),
            }
        }
    }

    fn pack_list(&mut self, items: &[i64], tail: i64) -> i64 {
        let mut acc = tail;
        for &it in items.iter().rev() {
            acc = self.alloc(SchemeVal::Pair(it, acc));
        }
        acc
    }

    fn as_num(&self, h: i64) -> Result<Num, HostError> {
        match self.get(h)? {
            SchemeVal::Int(n) => Ok(Num::Int(*n)),
            SchemeVal::Float(f) => Ok(Num::Float(*f)),
            _ => Err(HostError::Failed),
        }
    }

    fn as_int(&self, h: i64) -> Result<i64, HostError> {
        match self.get(h)? {
            SchemeVal::Int(n) => Ok(*n),
            _ => Err(HostError::Failed),
        }
    }

    fn eqv(&self, a: i64, b: i64) -> bool {
        if a == b {
            return true;
        }
        match (self.heap.get(a as usize), self.heap.get(b as usize)) {
            (Some(SchemeVal::Int(x)), Some(SchemeVal::Int(y))) => x == y,
            (Some(SchemeVal::Char(x)), Some(SchemeVal::Char(y))) => x == y,
            (Some(SchemeVal::Float(x)), Some(SchemeVal::Float(y))) => x == y,
            _ => false,
        }
    }

    fn equal(&self, a: i64, b: i64) -> bool {
        if self.eqv(a, b) {
            return true;
        }
        match (self.heap.get(a as usize), self.heap.get(b as usize)) {
            (Some(SchemeVal::Str(x)), Some(SchemeVal::Str(y))) => x == y,
            (Some(SchemeVal::Bytevector(x)), Some(SchemeVal::Bytevector(y))) => x == y,
            (Some(SchemeVal::Pair(a1, d1)), Some(SchemeVal::Pair(a2, d2))) => {
                self.equal(*a1, *a2) && self.equal(*d1, *d2)
            }
            (Some(SchemeVal::Vector(v1)), Some(SchemeVal::Vector(v2))) => {
                v1.len() == v2.len() && v1.iter().zip(v2).all(|(&x, &y)| self.equal(x, y))
            }
            _ => false,
        }
    }

    fn car_of(&self, h: i64) -> Result<i64, HostError> {
        match self.get(h)? {
            SchemeVal::Pair(a, _) => Ok(*a),
            _ => Err(HostError::Failed),
        }
    }

    fn cdr_of(&self, h: i64) -> Result<i64, HostError> {
        match self.get(h)? {
            SchemeVal::Pair(_, d) => Ok(*d),
            _ => Err(HostError::Failed),
        }
    }
}

#[derive(Clone, Copy)]
enum Num {
    Int(i64),
    Float(f64),
}

impl Num {
    fn as_f64(self) -> f64 {
        match self {
            Num::Int(n) => n as f64,
            Num::Float(f) => f,
        }
    }
}

fn bval(b: bool) -> i64 {
    if b { VAL_TRUE } else { VAL_FALSE }
}

fn h_char<W>(
    s: &mut SchemeHostState<W>,
    args: &[ValueRef<'_>],
    rets: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let [ValueRef::I64(cp)] = args else {
        unreachable!("verified HostSig");
    };
    let ch = char::from_u32(*cp as u32).ok_or(HostError::Failed)?;
    rets[0] = Value::I64(s.alloc(SchemeVal::Char(ch)));
    Ok(0)
}

fn h_bytevec_from_list<W>(
    s: &mut SchemeHostState<W>,
    args: &[ValueRef<'_>],
    rets: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let [ValueRef::I64(lst)] = args else {
        unreachable!("verified HostSig");
    };
    let elems = s.unpack_list(*lst)?;
    let mut bytes = Vec::with_capacity(elems.len());
    for e in elems {
        let n = s.as_int(e)?;
        if !(0..=255).contains(&n) {
            return Err(HostError::Failed);
        }
        bytes.push(n as u8);
    }
    rets[0] = Value::I64(s.alloc(SchemeVal::Bytevector(bytes)));
    Ok(0)
}

fn h_intern<W>(
    s: &mut SchemeHostState<W>,
    args: &[ValueRef<'_>],
    rets: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let [ValueRef::Str(name)] = args else {
        unreachable!("verified HostSig");
    };
    rets[0] = Value::I64(s.intern(name));
    Ok(0)
}

fn h_int<W>(
    s: &mut SchemeHostState<W>,
    args: &[ValueRef<'_>],
    rets: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let [ValueRef::I64(n)] = args else {
        unreachable!("verified HostSig");
    };
    rets[0] = Value::I64(s.alloc(SchemeVal::Int(*n)));
    Ok(0)
}

fn h_float<W>(
    s: &mut SchemeHostState<W>,
    args: &[ValueRef<'_>],
    rets: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let [ValueRef::F64(f)] = args else {
        unreachable!("verified HostSig");
    };
    rets[0] = Value::I64(s.alloc(SchemeVal::Float(*f)));
    Ok(0)
}

fn h_str<W>(
    s: &mut SchemeHostState<W>,
    args: &[ValueRef<'_>],
    rets: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let [ValueRef::Str(txt)] = args else {
        unreachable!("verified HostSig");
    };
    rets[0] = Value::I64(s.alloc(SchemeVal::Str((*txt).to_string())));
    Ok(0)
}

fn h_cons<W>(
    s: &mut SchemeHostState<W>,
    args: &[ValueRef<'_>],
    rets: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let [ValueRef::I64(a), ValueRef::I64(d)] = args else {
        unreachable!("verified HostSig");
    };
    rets[0] = Value::I64(s.alloc(SchemeVal::Pair(*a, *d)));
    Ok(0)
}

fn h_append2<W>(
    s: &mut SchemeHostState<W>,
    args: &[ValueRef<'_>],
    rets: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let [ValueRef::I64(a), ValueRef::I64(b)] = args else {
        unreachable!("verified HostSig");
    };
    let xs = s.unpack_list(*a)?;
    rets[0] = Value::I64(s.pack_list(&xs, *b));
    Ok(0)
}

fn h_list_to_vec<W>(
    s: &mut SchemeHostState<W>,
    args: &[ValueRef<'_>],
    rets: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let [ValueRef::I64(lst)] = args else {
        unreachable!("verified HostSig");
    };
    let xs = s.unpack_list(*lst)?;
    rets[0] = Value::I64(s.alloc(SchemeVal::Vector(xs)));
    Ok(0)
}

fn h_env_new<W>(
    s: &mut SchemeHostState<W>,
    _: &[ValueRef<'_>],
    rets: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    rets[0] = Value::I64(s.new_root_env());
    Ok(0)
}

fn h_env_define<W>(
    s: &mut SchemeHostState<W>,
    args: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let [ValueRef::I64(env), ValueRef::I64(sym), ValueRef::I64(val)] = args else {
        unreachable!("verified HostSig");
    };
    let frame = s.envs.get_mut(*env as usize).ok_or(HostError::Failed)?;
    frame.bindings.insert(*sym, *val);
    Ok(0)
}

fn h_env_set<W>(
    s: &mut SchemeHostState<W>,
    args: &[ValueRef<'_>],
    _: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let [ValueRef::I64(env), ValueRef::I64(sym), ValueRef::I64(val)] = args else {
        unreachable!("verified HostSig");
    };
    let mut cur = Some(*env as usize);
    while let Some(idx) = cur {
        let frame = s.envs.get_mut(idx).ok_or(HostError::Failed)?;
        if let Some(slot) = frame.bindings.get_mut(sym) {
            *slot = *val;
            return Ok(0);
        }
        cur = frame.parent;
    }
    Err(HostError::Failed)
}

fn h_env_lookup<W>(
    s: &mut SchemeHostState<W>,
    args: &[ValueRef<'_>],
    rets: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let [ValueRef::I64(env), ValueRef::I64(sym)] = args else {
        unreachable!("verified HostSig");
    };
    let mut cur = Some(*env as usize);
    while let Some(idx) = cur {
        let frame = s.envs.get(idx).ok_or(HostError::Failed)?;
        if let Some(&val) = frame.bindings.get(sym) {
            rets[0] = Value::I64(val);
            return Ok(0);
        }
        cur = frame.parent;
    }
    Err(HostError::Failed)
}

fn h_env_bind_params<W>(
    s: &mut SchemeHostState<W>,
    args: &[ValueRef<'_>],
    rets: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let [
        ValueRef::I64(parent),
        ValueRef::I64(params_list),
        ValueRef::I64(rest_sym),
        ValueRef::I64(args_list),
    ] = args
    else {
        unreachable!("verified HostSig");
    };
    let params = s.unpack_list(*params_list)?;
    let vals = s.unpack_list(*args_list)?;
    let mut bindings = HashMap::new();
    if *rest_sym == VAL_NIL {
        if params.len() != vals.len() {
            return Err(HostError::Failed);
        }
        for (p, v) in params.into_iter().zip(vals) {
            bindings.insert(p, v);
        }
    } else {
        if vals.len() < params.len() {
            return Err(HostError::Failed);
        }
        for (p, &v) in params.iter().zip(vals.iter()) {
            bindings.insert(*p, v);
        }
        let rest_list = s.pack_list(&vals[params.len()..], VAL_NIL);
        bindings.insert(*rest_sym, rest_list);
    }
    let idx = s.envs.len();
    s.envs.push(EnvFrame {
        parent: Some(*parent as usize),
        bindings,
    });
    rets[0] = Value::I64(idx as i64);
    Ok(0)
}

fn h_make_closure<W>(
    s: &mut SchemeHostState<W>,
    args: &[ValueRef<'_>],
    rets: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let [ValueRef::I64(fid), ValueRef::I64(env)] = args else {
        unreachable!("verified HostSig");
    };
    rets[0] = Value::I64(s.alloc(SchemeVal::Closure {
        func_id: *fid,
        env: *env,
    }));
    Ok(0)
}

fn h_call_dispatch<W>(
    s: &mut SchemeHostState<W>,
    args: &[ValueRef<'_>],
    rets: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let [ValueRef::I64(fn_val)] = args else {
        unreachable!("verified HostSig");
    };
    match *s.get(*fn_val)? {
        SchemeVal::Closure { func_id, env } => {
            rets[0] = Value::I64(func_id);
            rets[1] = Value::I64(env);
            Ok(0)
        }
        SchemeVal::Primitive(pid) => {
            rets[0] = Value::I64(DISPATCH_PRIMITIVE);
            rets[1] = Value::I64(pid);
            Ok(0)
        }
        SchemeVal::ApplyBuiltin => {
            rets[0] = Value::I64(DISPATCH_APPLY_BUILTIN);
            rets[1] = Value::I64(0);
            Ok(0)
        }
        _ => Err(HostError::Failed),
    }
}

/// Unpack `(apply proc arg1 ... argN tail-list)` into `(proc, flattened_args_list)`.
fn h_unpack_apply<W>(
    s: &mut SchemeHostState<W>,
    args: &[ValueRef<'_>],
    rets: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let [ValueRef::I64(arg_list)] = args else {
        unreachable!("verified HostSig");
    };
    let argv = s.unpack_list(*arg_list)?;
    if argv.len() < 2 {
        return Err(HostError::Failed);
    }
    let proc_val = argv[0];
    let tail_list = *argv.last().unwrap();
    // Validate tail_list is a proper list
    let _ = s.unpack_list(tail_list)?;
    let middle = &argv[1..argv.len() - 1];
    let flat = s.pack_list(middle, tail_list);
    rets[0] = Value::I64(proc_val);
    rets[1] = Value::I64(flat);
    Ok(0)
}

fn h_prim_apply<W: Write>(
    s: &mut SchemeHostState<W>,
    args: &[ValueRef<'_>],
    rets: &mut [Value],
    _: HostContext<'_, '_>,
) -> Result<u64, HostError> {
    let [ValueRef::I64(pid), ValueRef::I64(arg_list)] = args else {
        unreachable!("verified HostSig");
    };
    let argv = s.unpack_list(*arg_list)?;
    let out = match *pid {
        P_ADD => {
            let mut is_float = false;
            let mut isum = 0i64;
            let mut fsum = 0.0f64;
            for a in argv {
                match s.as_num(a)? {
                    Num::Int(n) => {
                        if is_float {
                            fsum += n as f64;
                        } else {
                            isum = isum.wrapping_add(n);
                        }
                    }
                    Num::Float(f) => {
                        if !is_float {
                            is_float = true;
                            fsum = isum as f64;
                        }
                        fsum += f;
                    }
                }
            }
            if is_float {
                s.alloc(SchemeVal::Float(fsum))
            } else {
                s.alloc(SchemeVal::Int(isum))
            }
        }
        P_SUB => {
            let (&first, rest) = argv.split_first().ok_or(HostError::Failed)?;
            let n0 = s.as_num(first)?;
            if rest.is_empty() {
                match n0 {
                    Num::Int(n) => s.alloc(SchemeVal::Int(n.wrapping_neg())),
                    Num::Float(f) => s.alloc(SchemeVal::Float(-f)),
                }
            } else {
                let mut is_float = matches!(n0, Num::Float(_));
                let mut iacc = match n0 {
                    Num::Int(n) => n,
                    Num::Float(_) => 0,
                };
                let mut facc = n0.as_f64();
                for &a in rest {
                    match s.as_num(a)? {
                        Num::Int(n) => {
                            if is_float {
                                facc -= n as f64;
                            } else {
                                iacc = iacc.wrapping_sub(n);
                            }
                        }
                        Num::Float(f) => {
                            if !is_float {
                                is_float = true;
                                facc = iacc as f64;
                            }
                            facc -= f;
                        }
                    }
                }
                if is_float {
                    s.alloc(SchemeVal::Float(facc))
                } else {
                    s.alloc(SchemeVal::Int(iacc))
                }
            }
        }
        P_MUL => {
            let mut is_float = false;
            let mut iprod = 1i64;
            let mut fprod = 1.0f64;
            for a in argv {
                match s.as_num(a)? {
                    Num::Int(n) => {
                        if is_float {
                            fprod *= n as f64;
                        } else {
                            iprod = iprod.wrapping_mul(n);
                        }
                    }
                    Num::Float(f) => {
                        if !is_float {
                            is_float = true;
                            fprod = iprod as f64;
                        }
                        fprod *= f;
                    }
                }
            }
            if is_float {
                s.alloc(SchemeVal::Float(fprod))
            } else {
                s.alloc(SchemeVal::Int(iprod))
            }
        }
        P_DIV => {
            let (&first, rest) = argv.split_first().ok_or(HostError::Failed)?;
            let n0 = s.as_num(first)?;
            if rest.is_empty() {
                let d = n0.as_f64();
                if d == 0.0 {
                    return Err(HostError::Failed);
                }
                s.alloc(SchemeVal::Float(1.0 / d))
            } else if let Num::Int(mut iacc) = n0
                && rest.iter().all(|&a| matches!(s.as_num(a), Ok(Num::Int(_))))
            {
                let mut exact = true;
                let mut facc = iacc as f64;
                for &a in rest {
                    let d = s.as_int(a)?;
                    if d == 0 {
                        return Err(HostError::Failed);
                    }
                    if exact && iacc % d == 0 {
                        iacc /= d;
                        facc = iacc as f64;
                    } else {
                        exact = false;
                        facc /= d as f64;
                    }
                }
                if exact {
                    s.alloc(SchemeVal::Int(iacc))
                } else {
                    s.alloc(SchemeVal::Float(facc))
                }
            } else {
                let mut facc = n0.as_f64();
                for &a in rest {
                    let d = s.as_num(a)?.as_f64();
                    if d == 0.0 {
                        return Err(HostError::Failed);
                    }
                    facc /= d;
                }
                s.alloc(SchemeVal::Float(facc))
            }
        }
        P_QUOTIENT => {
            let [a, b] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let (x, y) = (s.as_int(*a)?, s.as_int(*b)?);
            if y == 0 {
                return Err(HostError::Failed);
            }
            s.alloc(SchemeVal::Int(x.wrapping_div(y)))
        }
        P_REMAINDER => {
            let [a, b] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let (x, y) = (s.as_int(*a)?, s.as_int(*b)?);
            if y == 0 {
                return Err(HostError::Failed);
            }
            s.alloc(SchemeVal::Int(x.wrapping_rem(y)))
        }
        P_MODULO => {
            let [a, b] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let (x, y) = (s.as_int(*a)?, s.as_int(*b)?);
            if y == 0 {
                return Err(HostError::Failed);
            }
            let r = x.wrapping_rem(y);
            let m = if r != 0 && (r < 0) != (y < 0) {
                r + y
            } else {
                r
            };
            s.alloc(SchemeVal::Int(m))
        }
        P_NUM_EQ | P_LT | P_GT | P_LE | P_GE => {
            if argv.len() < 2 {
                return Err(HostError::Failed);
            }
            let mut ok = true;
            for w in argv.windows(2) {
                let (x, y) = (s.as_num(w[0])?.as_f64(), s.as_num(w[1])?.as_f64());
                let step = match *pid {
                    P_NUM_EQ => x == y,
                    P_LT => x < y,
                    P_GT => x > y,
                    P_LE => x <= y,
                    P_GE => x >= y,
                    _ => unreachable!(),
                };
                if !step {
                    ok = false;
                    break;
                }
            }
            bval(ok)
        }
        P_ZERO => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            bval(s.as_num(*a)?.as_f64() == 0.0)
        }
        P_POS => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            bval(s.as_num(*a)?.as_f64() > 0.0)
        }
        P_NEG => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            bval(s.as_num(*a)?.as_f64() < 0.0)
        }
        P_EVEN => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            bval(s.as_int(*a)? % 2 == 0)
        }
        P_ODD => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            bval(s.as_int(*a)? % 2 != 0)
        }
        P_ABS => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            match s.as_num(*a)? {
                Num::Int(n) => s.alloc(SchemeVal::Int(n.wrapping_abs())),
                Num::Float(f) => s.alloc(SchemeVal::Float(f.abs())),
            }
        }
        P_MIN | P_MAX => {
            let (&first, rest) = argv.split_first().ok_or(HostError::Failed)?;
            let mut best = first;
            let mut best_v = s.as_num(first)?.as_f64();
            for &a in rest {
                let v = s.as_num(a)?.as_f64();
                let take = if *pid == P_MIN {
                    v < best_v
                } else {
                    v > best_v
                };
                if take {
                    best = a;
                    best_v = v;
                }
            }
            best
        }
        P_NOT => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            bval(*a == VAL_FALSE)
        }
        P_BOOL_P => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            bval(matches!(s.get(*a)?, SchemeVal::Bool(_)))
        }
        P_NULL_P => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            bval(*a == VAL_NIL)
        }
        P_PAIR_P => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            bval(matches!(s.get(*a)?, SchemeVal::Pair(_, _)))
        }
        P_LIST_P => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let mut slow = *a;
            let mut fast = *a;
            let mut is_list = false;
            loop {
                match s.get(fast)? {
                    SchemeVal::Nil => {
                        is_list = true;
                        break;
                    }
                    SchemeVal::Pair(_, d1) => match s.get(*d1)? {
                        SchemeVal::Nil => {
                            is_list = true;
                            break;
                        }
                        SchemeVal::Pair(_, d2) => {
                            fast = *d2;
                            if let SchemeVal::Pair(_, sd) = s.get(slow)? {
                                slow = *sd;
                            }
                            if slow == fast {
                                break;
                            }
                        }
                        _ => break,
                    },
                    _ => break,
                }
            }
            bval(is_list)
        }
        P_NUM_P | P_REAL_P => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            bval(matches!(
                s.get(*a)?,
                SchemeVal::Int(_) | SchemeVal::Float(_)
            ))
        }
        P_INT_P => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            bval(matches!(s.get(*a)?, SchemeVal::Int(_)))
        }
        P_STR_P => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            bval(matches!(s.get(*a)?, SchemeVal::Str(_)))
        }
        P_SYM_P => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            bval(matches!(s.get(*a)?, SchemeVal::Symbol(_)))
        }
        P_VEC_P => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            bval(matches!(s.get(*a)?, SchemeVal::Vector(_)))
        }
        P_PROC_P => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            bval(matches!(
                s.get(*a)?,
                SchemeVal::Closure { .. } | SchemeVal::Primitive(_) | SchemeVal::ApplyBuiltin
            ))
        }
        P_EQ | P_EQV => {
            let [a, b] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            bval(s.eqv(*a, *b))
        }
        P_EQUAL => {
            let [a, b] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            bval(s.equal(*a, *b))
        }
        P_CONS => {
            let [a, d] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            s.alloc(SchemeVal::Pair(*a, *d))
        }
        P_CAR => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            s.car_of(*a)?
        }
        P_CDR => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            s.cdr_of(*a)?
        }
        P_SET_CAR => {
            let [p, v] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            match s.heap.get_mut(*p as usize) {
                Some(SchemeVal::Pair(car, _)) => {
                    *car = *v;
                    VAL_VOID
                }
                _ => return Err(HostError::Failed),
            }
        }
        P_SET_CDR => {
            let [p, v] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            match s.heap.get_mut(*p as usize) {
                Some(SchemeVal::Pair(_, cdr)) => {
                    *cdr = *v;
                    VAL_VOID
                }
                _ => return Err(HostError::Failed),
            }
        }
        P_CAAR => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let t = s.car_of(*a)?;
            s.car_of(t)?
        }
        P_CADR => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let t = s.cdr_of(*a)?;
            s.car_of(t)?
        }
        P_CDAR => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let t = s.car_of(*a)?;
            s.cdr_of(t)?
        }
        P_CDDR => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let t = s.cdr_of(*a)?;
            s.cdr_of(t)?
        }
        P_CADDR => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let t1 = s.cdr_of(*a)?;
            let t2 = s.cdr_of(t1)?;
            s.car_of(t2)?
        }
        P_LIST => *arg_list,
        P_LENGTH => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let n = s.unpack_list(*a)?.len() as i64;
            s.alloc(SchemeVal::Int(n))
        }
        P_APPEND => {
            if argv.is_empty() {
                VAL_NIL
            } else {
                let mut acc = *argv.last().unwrap();
                for &lst in argv[..argv.len() - 1].iter().rev() {
                    let xs = s.unpack_list(lst)?;
                    acc = s.pack_list(&xs, acc);
                }
                acc
            }
        }
        P_REVERSE => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let mut xs = s.unpack_list(*a)?;
            xs.reverse();
            s.pack_list(&xs, VAL_NIL)
        }
        P_LIST_REF => {
            let [lst, k] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let idx = s.as_int(*k)?;
            let xs = s.unpack_list(*lst)?;
            if idx < 0 || (idx as usize) >= xs.len() {
                return Err(HostError::Failed);
            }
            xs[idx as usize]
        }
        P_LIST_TAIL => {
            let [lst, k] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let idx = s.as_int(*k)?;
            if idx < 0 {
                return Err(HostError::Failed);
            }
            let mut cur = *lst;
            for _ in 0..idx {
                cur = s.cdr_of(cur)?;
            }
            cur
        }
        P_ASSOC => {
            let [key, alist] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let pairs = s.unpack_list(*alist)?;
            let mut found = VAL_FALSE;
            for p in pairs {
                let k = s.car_of(p)?;
                if s.equal(*key, k) {
                    found = p;
                    break;
                }
            }
            found
        }
        P_MEMBER => {
            let [key, lst] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let mut cur = *lst;
            let mut found = VAL_FALSE;
            loop {
                match s.get(cur)? {
                    SchemeVal::Nil => break,
                    SchemeVal::Pair(a, d) => {
                        if s.equal(*key, *a) {
                            found = cur;
                            break;
                        }
                        cur = *d;
                    }
                    _ => return Err(HostError::Failed),
                }
            }
            found
        }
        P_VECTOR => s.alloc(SchemeVal::Vector(argv)),
        P_MAKE_VECTOR => {
            let k = s.as_int(*argv.first().ok_or(HostError::Failed)?)?;
            if k < 0 {
                return Err(HostError::Failed);
            }
            let fill = argv.get(1).copied().unwrap_or(VAL_FALSE);
            s.alloc(SchemeVal::Vector(vec![fill; k as usize]))
        }
        P_VEC_LEN => {
            let [v] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let SchemeVal::Vector(elems) = s.get(*v)? else {
                return Err(HostError::Failed);
            };
            let len = elems.len() as i64;
            s.alloc(SchemeVal::Int(len))
        }
        P_VEC_REF => {
            let [v, k] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let idx = s.as_int(*k)?;
            let SchemeVal::Vector(elems) = s.get(*v)? else {
                return Err(HostError::Failed);
            };
            if idx < 0 || (idx as usize) >= elems.len() {
                return Err(HostError::Failed);
            }
            elems[idx as usize]
        }
        P_VEC_SET => {
            let [v, k, val] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let idx = s.as_int(*k)?;
            let Some(SchemeVal::Vector(elems)) = s.heap.get_mut(*v as usize) else {
                return Err(HostError::Failed);
            };
            if idx < 0 || (idx as usize) >= elems.len() {
                return Err(HostError::Failed);
            }
            elems[idx as usize] = *val;
            VAL_VOID
        }
        P_VEC_TO_LIST => {
            if argv.is_empty() || argv.len() > 3 {
                return Err(HostError::Failed);
            }
            let SchemeVal::Vector(elems) = s.get(argv[0])? else {
                return Err(HostError::Failed);
            };
            let len = elems.len();
            let start = if argv.len() >= 2 {
                s.as_int(argv[1])? as usize
            } else {
                0
            };
            let end = if argv.len() == 3 {
                s.as_int(argv[2])? as usize
            } else {
                len
            };
            if start > end || end > len {
                return Err(HostError::Failed);
            }
            let slice = elems[start..end].to_vec();
            s.pack_list(&slice, VAL_NIL)
        }
        P_LIST_TO_VEC => {
            let [lst] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let xs = s.unpack_list(*lst)?;
            s.alloc(SchemeVal::Vector(xs))
        }
        P_STR_LEN => {
            let [st] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let SchemeVal::Str(txt) = s.get(*st)? else {
                return Err(HostError::Failed);
            };
            let len = txt.chars().count() as i64;
            s.alloc(SchemeVal::Int(len))
        }
        P_STR_APPEND => {
            let mut buf = String::new();
            for a in argv {
                let SchemeVal::Str(txt) = s.get(a)? else {
                    return Err(HostError::Failed);
                };
                buf.push_str(txt);
            }
            s.alloc(SchemeVal::Str(buf))
        }
        P_NUM_TO_STR => {
            if argv.is_empty() || argv.len() > 2 {
                return Err(HostError::Failed);
            }
            let radix = if argv.len() == 2 {
                s.as_int(argv[1])?
            } else {
                10
            };
            let txt = match (s.as_num(argv[0])?, radix) {
                (Num::Int(n), 2) => {
                    if n < 0 {
                        format!("-{:b}", n.unsigned_abs())
                    } else {
                        format!("{n:b}")
                    }
                }
                (Num::Int(n), 8) => {
                    if n < 0 {
                        format!("-{:o}", n.unsigned_abs())
                    } else {
                        format!("{n:o}")
                    }
                }
                (Num::Int(n), 10) => n.to_string(),
                (Num::Int(n), 16) => {
                    if n < 0 {
                        format!("-{:x}", n.unsigned_abs())
                    } else {
                        format!("{n:x}")
                    }
                }
                (Num::Float(_), 10) => s.format_val(argv[0], false),
                _ => return Err(HostError::Failed),
            };
            s.alloc(SchemeVal::Str(txt))
        }
        P_STR_TO_NUM => {
            if argv.is_empty() || argv.len() > 2 {
                return Err(HostError::Failed);
            }
            let radix = if argv.len() == 2 {
                let r = s.as_int(argv[1])?;
                if !(2..=36).contains(&r) {
                    return Err(HostError::Failed);
                }
                r as u32
            } else {
                10
            };
            let SchemeVal::Str(txt) = s.get(argv[0])? else {
                return Err(HostError::Failed);
            };
            let t = txt.trim();
            if let Ok(n) = i64::from_str_radix(t, radix) {
                s.alloc(SchemeVal::Int(n))
            } else if radix == 10
                && let Ok(f) = t.parse::<f64>()
            {
                s.alloc(SchemeVal::Float(f))
            } else {
                VAL_FALSE
            }
        }
        P_SYM_TO_STR => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let SchemeVal::Symbol(sym) = s.get(*a)? else {
                return Err(HostError::Failed);
            };
            let cloned = sym.clone();
            s.alloc(SchemeVal::Str(cloned))
        }
        P_STR_TO_SYM => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let SchemeVal::Str(txt) = s.get(*a)? else {
                return Err(HostError::Failed);
            };
            let cloned = txt.clone();
            s.intern(&cloned)
        }
        P_DISPLAY => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let txt = s.format_val(*a, false);
            s.writer
                .write_all(txt.as_bytes())
                .map_err(|_| HostError::Failed)?;
            let _ = s.writer.flush();
            VAL_VOID
        }
        P_WRITE => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let txt = s.format_val(*a, true);
            s.writer
                .write_all(txt.as_bytes())
                .map_err(|_| HostError::Failed)?;
            let _ = s.writer.flush();
            VAL_VOID
        }
        P_NEWLINE => {
            s.writer.write_all(b"\n").map_err(|_| HostError::Failed)?;
            let _ = s.writer.flush();
            VAL_VOID
        }
        P_BOOL_EQ => {
            if argv.len() < 2 {
                return Err(HostError::Failed);
            }
            let SchemeVal::Bool(first) = *s.get(argv[0])? else {
                return Err(HostError::Failed);
            };
            let mut ok = true;
            for &a in &argv[1..] {
                let SchemeVal::Bool(b) = *s.get(a)? else {
                    return Err(HostError::Failed);
                };
                if b != first {
                    ok = false;
                }
            }
            bval(ok)
        }
        P_SYM_EQ => {
            if argv.len() < 2 {
                return Err(HostError::Failed);
            }
            let SchemeVal::Symbol(_) = s.get(argv[0])? else {
                return Err(HostError::Failed);
            };
            let first = argv[0];
            let mut ok = true;
            for &a in &argv[1..] {
                let SchemeVal::Symbol(_) = s.get(a)? else {
                    return Err(HostError::Failed);
                };
                if a != first {
                    ok = false;
                }
            }
            bval(ok)
        }
        P_STR_EQ | P_STR_CI_EQ => {
            if argv.len() < 2 {
                return Err(HostError::Failed);
            }
            let SchemeVal::Str(first) = s.get(argv[0])? else {
                return Err(HostError::Failed);
            };
            let first = first.clone();
            let mut ok = true;
            for &a in &argv[1..] {
                let SchemeVal::Str(other) = s.get(a)? else {
                    return Err(HostError::Failed);
                };
                let eq = if *pid == P_STR_EQ {
                    first == *other
                } else {
                    first.to_lowercase() == other.to_lowercase()
                };
                if !eq {
                    ok = false;
                }
            }
            bval(ok)
        }
        P_MEMQ | P_MEMV => {
            let [key, lst] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let mut cur = *lst;
            let mut found = VAL_FALSE;
            loop {
                match s.get(cur)? {
                    SchemeVal::Nil => break,
                    SchemeVal::Pair(a, d) => {
                        if s.eqv(*key, *a) {
                            found = cur;
                            break;
                        }
                        cur = *d;
                    }
                    _ => return Err(HostError::Failed),
                }
            }
            found
        }
        P_ASSQ | P_ASSV => {
            let [key, alist] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let pairs = s.unpack_list(*alist)?;
            let mut found = VAL_FALSE;
            for p in pairs {
                let k = s.car_of(p)?;
                if s.eqv(*key, k) {
                    found = p;
                    break;
                }
            }
            found
        }
        P_MAKE_LIST => {
            let k = s.as_int(*argv.first().ok_or(HostError::Failed)?)?;
            if k < 0 {
                return Err(HostError::Failed);
            }
            let fill = argv.get(1).copied().unwrap_or(VAL_FALSE);
            let items = vec![fill; k as usize];
            s.pack_list(&items, VAL_NIL)
        }
        P_LIST_SET => {
            let [lst, k, val] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let idx = s.as_int(*k)?;
            if idx < 0 {
                return Err(HostError::Failed);
            }
            let mut cur = *lst;
            for _ in 0..idx {
                cur = s.cdr_of(cur)?;
            }
            match s.heap.get_mut(cur as usize) {
                Some(SchemeVal::Pair(car, _)) => {
                    *car = *val;
                    VAL_VOID
                }
                _ => return Err(HostError::Failed),
            }
        }
        P_LIST_COPY => {
            let [obj] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let mut elems = Vec::new();
            let mut cur = *obj;
            let tail = loop {
                match s.get(cur)? {
                    SchemeVal::Pair(a, d) => {
                        elems.push(*a);
                        cur = *d;
                    }
                    _ => break cur,
                }
            };
            if elems.is_empty() {
                *obj
            } else {
                s.pack_list(&elems, tail)
            }
        }
        P_EXACT_P => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            bval(matches!(s.get(*a)?, SchemeVal::Int(_)))
        }
        P_INEXACT_P => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            bval(matches!(s.get(*a)?, SchemeVal::Float(_)))
        }
        P_EXACT => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            match s.as_num(*a)? {
                Num::Int(n) => s.alloc(SchemeVal::Int(n)),
                Num::Float(f) => s.alloc(SchemeVal::Int(f.round() as i64)),
            }
        }
        P_INEXACT => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            s.alloc(SchemeVal::Float(s.as_num(*a)?.as_f64()))
        }
        P_FLOOR | P_CEILING | P_TRUNCATE | P_ROUND => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            match s.as_num(*a)? {
                Num::Int(n) => s.alloc(SchemeVal::Int(n)),
                Num::Float(f) => {
                    let v = match *pid {
                        P_FLOOR => f.floor(),
                        P_CEILING => f.ceil(),
                        P_TRUNCATE => f.trunc(),
                        P_ROUND => f.round_ties_even(),
                        _ => unreachable!(),
                    };
                    s.alloc(SchemeVal::Float(v))
                }
            }
        }
        P_SQRT => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            match s.as_num(*a)? {
                Num::Int(n) if n >= 0 => {
                    let r = (n as f64).sqrt();
                    let ri = r as i64;
                    if ri * ri == n {
                        s.alloc(SchemeVal::Int(ri))
                    } else {
                        s.alloc(SchemeVal::Float(r))
                    }
                }
                other => s.alloc(SchemeVal::Float(other.as_f64().sqrt())),
            }
        }
        P_EXPT => {
            let [a, b] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            match (s.as_num(*a)?, s.as_num(*b)?) {
                (Num::Int(base), Num::Int(exp)) if exp >= 0 => {
                    s.alloc(SchemeVal::Int(base.wrapping_pow(exp as u32)))
                }
                (x, y) => s.alloc(SchemeVal::Float(x.as_f64().powf(y.as_f64()))),
            }
        }
        P_GCD => {
            fn gcd_i64(mut a: i64, mut b: i64) -> i64 {
                a = a.abs();
                b = b.abs();
                while b != 0 {
                    let t = a % b;
                    a = b;
                    b = t;
                }
                a
            }
            let mut acc = 0i64;
            for a in argv {
                acc = gcd_i64(acc, s.as_int(a)?);
            }
            s.alloc(SchemeVal::Int(acc))
        }
        P_LCM => {
            fn gcd_i64(mut a: i64, mut b: i64) -> i64 {
                a = a.abs();
                b = b.abs();
                while b != 0 {
                    let t = a % b;
                    a = b;
                    b = t;
                }
                a
            }
            let mut acc = 1i64;
            for a in argv {
                let v = s.as_int(a)?.abs();
                if acc == 0 || v == 0 {
                    acc = 0;
                } else {
                    acc = (acc / gcd_i64(acc, v)).wrapping_mul(v);
                }
            }
            s.alloc(SchemeVal::Int(acc))
        }
        P_VEC_COPY => {
            if argv.is_empty() || argv.len() > 3 {
                return Err(HostError::Failed);
            }
            let SchemeVal::Vector(elems) = s.get(argv[0])? else {
                return Err(HostError::Failed);
            };
            let len = elems.len();
            let start = if argv.len() >= 2 {
                s.as_int(argv[1])? as usize
            } else {
                0
            };
            let end = if argv.len() == 3 {
                s.as_int(argv[2])? as usize
            } else {
                len
            };
            if start > end || end > len {
                return Err(HostError::Failed);
            }
            let copied = elems[start..end].to_vec();
            s.alloc(SchemeVal::Vector(copied))
        }
        P_VEC_COPY_BANG => {
            // (vector-copy! to at from [start [end]])
            if argv.len() < 3 || argv.len() > 5 {
                return Err(HostError::Failed);
            }
            let to_h = argv[0];
            let at = s.as_int(argv[1])? as usize;
            let from_h = argv[2];
            let src_elems = match s.get(from_h)? {
                SchemeVal::Vector(v) => v.clone(),
                _ => return Err(HostError::Failed),
            };
            let start = if argv.len() >= 4 {
                s.as_int(argv[3])? as usize
            } else {
                0
            };
            let end = if argv.len() == 5 {
                s.as_int(argv[4])? as usize
            } else {
                src_elems.len()
            };
            if start > end || end > src_elems.len() {
                return Err(HostError::Failed);
            }
            let count = end - start;
            let Some(SchemeVal::Vector(dst_elems)) = s.heap.get_mut(to_h as usize) else {
                return Err(HostError::Failed);
            };
            if at + count > dst_elems.len() {
                return Err(HostError::Failed);
            }
            dst_elems[at..at + count].copy_from_slice(&src_elems[start..end]);
            VAL_VOID
        }
        P_VEC_FILL => {
            // (vector-fill! vec fill [start [end]])
            if argv.len() < 2 || argv.len() > 4 {
                return Err(HostError::Failed);
            }
            let v_h = argv[0];
            let fill = argv[1];
            let start = if argv.len() >= 3 {
                Some(s.as_int(argv[2])? as usize)
            } else {
                None
            };
            let end = if argv.len() == 4 {
                Some(s.as_int(argv[3])? as usize)
            } else {
                None
            };
            let Some(SchemeVal::Vector(elems)) = s.heap.get_mut(v_h as usize) else {
                return Err(HostError::Failed);
            };
            let s_idx = start.unwrap_or(0);
            let e_idx = end.unwrap_or(elems.len());
            if s_idx > e_idx || e_idx > elems.len() {
                return Err(HostError::Failed);
            }
            elems[s_idx..e_idx].fill(fill);
            VAL_VOID
        }
        P_VEC_APPEND => {
            let mut out_vec = Vec::new();
            for a in argv {
                let SchemeVal::Vector(elems) = s.get(a)? else {
                    return Err(HostError::Failed);
                };
                out_vec.extend_from_slice(elems);
            }
            s.alloc(SchemeVal::Vector(out_vec))
        }
        P_VALUES => {
            if argv.len() == 1 {
                argv[0]
            } else {
                s.alloc(SchemeVal::Values(argv))
            }
        }
        P_STRING_COPY | P_SUBSTRING => {
            if argv.is_empty() || argv.len() > 3 {
                return Err(HostError::Failed);
            }
            let SchemeVal::Str(txt) = s.get(argv[0])? else {
                return Err(HostError::Failed);
            };
            let chars: Vec<char> = txt.chars().collect();
            let start = if argv.len() >= 2 {
                s.as_int(argv[1])? as usize
            } else {
                0
            };
            let end = if argv.len() == 3 {
                s.as_int(argv[2])? as usize
            } else {
                chars.len()
            };
            if start > end || end > chars.len() {
                return Err(HostError::Failed);
            }
            let sub: String = chars[start..end].iter().collect();
            s.alloc(SchemeVal::Str(sub))
        }
        // ---- 6.6 Characters ----
        P_CHAR_P => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            bval(matches!(s.get(*a)?, SchemeVal::Char(_)))
        }
        P_CHAR_EQ | P_CHAR_LT | P_CHAR_GT | P_CHAR_LE | P_CHAR_GE | P_CHAR_CI_EQ | P_CHAR_CI_LT
        | P_CHAR_CI_GT | P_CHAR_CI_LE | P_CHAR_CI_GE => {
            if argv.len() < 2 {
                return Err(HostError::Failed);
            }
            let ci = matches!(
                *pid,
                P_CHAR_CI_EQ | P_CHAR_CI_LT | P_CHAR_CI_GT | P_CHAR_CI_LE | P_CHAR_CI_GE
            );
            let mut prev = match s.get(argv[0])? {
                SchemeVal::Char(c) => {
                    if ci {
                        c.to_lowercase().next().unwrap_or(*c)
                    } else {
                        *c
                    }
                }
                _ => return Err(HostError::Failed),
            };
            let mut ok = true;
            for &a in &argv[1..] {
                let cur = match s.get(a)? {
                    SchemeVal::Char(c) => {
                        if ci {
                            c.to_lowercase().next().unwrap_or(*c)
                        } else {
                            *c
                        }
                    }
                    _ => return Err(HostError::Failed),
                };
                let step = match *pid {
                    P_CHAR_EQ | P_CHAR_CI_EQ => prev == cur,
                    P_CHAR_LT | P_CHAR_CI_LT => prev < cur,
                    P_CHAR_GT | P_CHAR_CI_GT => prev > cur,
                    P_CHAR_LE | P_CHAR_CI_LE => prev <= cur,
                    P_CHAR_GE | P_CHAR_CI_GE => prev >= cur,
                    _ => unreachable!(),
                };
                if !step {
                    ok = false;
                    break;
                }
                prev = cur;
            }
            bval(ok)
        }
        P_CHAR_ALPHA_P | P_CHAR_NUM_P | P_CHAR_WS_P | P_CHAR_UPPER_P | P_CHAR_LOWER_P => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let SchemeVal::Char(c) = *s.get(*a)? else {
                return Err(HostError::Failed);
            };
            let res = match *pid {
                P_CHAR_ALPHA_P => c.is_alphabetic(),
                P_CHAR_NUM_P => c.is_numeric(),
                P_CHAR_WS_P => c.is_whitespace(),
                P_CHAR_UPPER_P => c.is_uppercase(),
                P_CHAR_LOWER_P => c.is_lowercase(),
                _ => unreachable!(),
            };
            bval(res)
        }
        P_DIGIT_VALUE => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let SchemeVal::Char(c) = *s.get(*a)? else {
                return Err(HostError::Failed);
            };
            let u = u32::from(c);
            let dv: Option<u32> = match u {
                0x0030..=0x0039 => Some(u - 0x0030), // ASCII 0-9
                0x0660..=0x0669 => Some(u - 0x0660), // Arabic-Indic
                0x06F0..=0x06F9 => Some(u - 0x06F0), // Extended Arabic-Indic
                0x0966..=0x096F => Some(u - 0x0966), // Devanagari
                0x0AE6..=0x0AEF => Some(u - 0x0AE6), // Gujarati
                0x0E50..=0x0E59 => Some(u - 0x0E50), // Thai
                _ => None,
            };
            match dv {
                Some(d) => s.alloc(SchemeVal::Int(i64::from(d))),
                None => VAL_FALSE,
            }
        }
        P_CHAR_TO_INT => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let SchemeVal::Char(c) = *s.get(*a)? else {
                return Err(HostError::Failed);
            };
            s.alloc(SchemeVal::Int(i64::from(u32::from(c))))
        }
        P_INT_TO_CHAR => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let n = s.as_int(*a)?;
            let ch = u32::try_from(n)
                .ok()
                .and_then(char::from_u32)
                .ok_or(HostError::Failed)?;
            s.alloc(SchemeVal::Char(ch))
        }
        P_CHAR_UPCASE | P_CHAR_DOWNCASE | P_CHAR_FOLDCASE => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let SchemeVal::Char(c) = *s.get(*a)? else {
                return Err(HostError::Failed);
            };
            let out_c = match *pid {
                P_CHAR_UPCASE => c.to_uppercase().next().unwrap_or(c),
                P_CHAR_DOWNCASE | P_CHAR_FOLDCASE => c.to_lowercase().next().unwrap_or(c),
                _ => unreachable!(),
            };
            s.alloc(SchemeVal::Char(out_c))
        }
        // ---- 6.7 Strings ----
        P_MAKE_STRING => {
            if argv.is_empty() || argv.len() > 2 {
                return Err(HostError::Failed);
            }
            let k = s.as_int(argv[0])?;
            if k < 0 {
                return Err(HostError::Failed);
            }
            let fill = if argv.len() == 2 {
                match *s.get(argv[1])? {
                    SchemeVal::Char(c) => c,
                    _ => return Err(HostError::Failed),
                }
            } else {
                ' '
            };
            let txt: String = std::iter::repeat_n(fill, k as usize).collect();
            s.alloc(SchemeVal::Str(txt))
        }
        P_STRING => {
            let mut txt = String::with_capacity(argv.len());
            for &a in &argv {
                let SchemeVal::Char(c) = *s.get(a)? else {
                    return Err(HostError::Failed);
                };
                txt.push(c);
            }
            s.alloc(SchemeVal::Str(txt))
        }
        P_STRING_REF => {
            let [st, k] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let idx = s.as_int(*k)?;
            let SchemeVal::Str(txt) = s.get(*st)? else {
                return Err(HostError::Failed);
            };
            let ch = usize::try_from(idx)
                .ok()
                .and_then(|i| txt.chars().nth(i))
                .ok_or(HostError::Failed)?;
            s.alloc(SchemeVal::Char(ch))
        }
        P_STRING_SET => {
            let [st, k, ch_h] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let idx = s.as_int(*k)?;
            let SchemeVal::Char(ch) = *s.get(*ch_h)? else {
                return Err(HostError::Failed);
            };
            let SchemeVal::Str(txt) = s.get(*st)? else {
                return Err(HostError::Failed);
            };
            let mut chars: Vec<char> = txt.chars().collect();
            let i = usize::try_from(idx).map_err(|_| HostError::Failed)?;
            if i >= chars.len() {
                return Err(HostError::Failed);
            }
            chars[i] = ch;
            let updated: String = chars.into_iter().collect();
            if let Some(SchemeVal::Str(slot)) = s.heap.get_mut(*st as usize) {
                *slot = updated;
            }
            VAL_VOID
        }
        P_STR_LT | P_STR_GT | P_STR_LE | P_STR_GE | P_STR_CI_LT | P_STR_CI_GT | P_STR_CI_LE
        | P_STR_CI_GE => {
            if argv.len() < 2 {
                return Err(HostError::Failed);
            }
            let ci = matches!(*pid, P_STR_CI_LT | P_STR_CI_GT | P_STR_CI_LE | P_STR_CI_GE);
            let mut prev = match s.get(argv[0])? {
                SchemeVal::Str(t) => {
                    if ci {
                        t.to_lowercase()
                    } else {
                        t.clone()
                    }
                }
                _ => return Err(HostError::Failed),
            };
            let mut ok = true;
            for &a in &argv[1..] {
                let cur = match s.get(a)? {
                    SchemeVal::Str(t) => {
                        if ci {
                            t.to_lowercase()
                        } else {
                            t.clone()
                        }
                    }
                    _ => return Err(HostError::Failed),
                };
                let step = match *pid {
                    P_STR_LT | P_STR_CI_LT => prev < cur,
                    P_STR_GT | P_STR_CI_GT => prev > cur,
                    P_STR_LE | P_STR_CI_LE => prev <= cur,
                    P_STR_GE | P_STR_CI_GE => prev >= cur,
                    _ => unreachable!(),
                };
                if !step {
                    ok = false;
                    break;
                }
                prev = cur;
            }
            bval(ok)
        }
        P_STR_UPCASE | P_STR_DOWNCASE | P_STR_FOLDCASE => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let SchemeVal::Str(txt) = s.get(*a)? else {
                return Err(HostError::Failed);
            };
            let res = match *pid {
                P_STR_UPCASE => txt.to_uppercase(),
                P_STR_DOWNCASE => txt.to_lowercase(),
                P_STR_FOLDCASE => txt
                    .replace('ß', "ss")
                    .replace('ſ', "s")
                    .replace('ς', "σ")
                    .to_lowercase(),
                _ => unreachable!(),
            };
            s.alloc(SchemeVal::Str(res))
        }
        P_STR_TO_LIST => {
            if argv.is_empty() || argv.len() > 3 {
                return Err(HostError::Failed);
            }
            let SchemeVal::Str(txt) = s.get(argv[0])? else {
                return Err(HostError::Failed);
            };
            let chars: Vec<char> = txt.chars().collect();
            let start = if argv.len() >= 2 {
                s.as_int(argv[1])? as usize
            } else {
                0
            };
            let end = if argv.len() == 3 {
                s.as_int(argv[2])? as usize
            } else {
                chars.len()
            };
            if start > end || end > chars.len() {
                return Err(HostError::Failed);
            }
            let handles: Vec<i64> = chars[start..end]
                .iter()
                .map(|&c| s.alloc(SchemeVal::Char(c)))
                .collect();
            s.pack_list(&handles, VAL_NIL)
        }
        P_LIST_TO_STR => {
            let [lst] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let items = s.unpack_list(*lst)?;
            let mut out_s = String::with_capacity(items.len());
            for item in items {
                let SchemeVal::Char(c) = *s.get(item)? else {
                    return Err(HostError::Failed);
                };
                out_s.push(c);
            }
            s.alloc(SchemeVal::Str(out_s))
        }
        P_STR_FILL => {
            if argv.len() < 2 || argv.len() > 4 {
                return Err(HostError::Failed);
            }
            let SchemeVal::Char(fill) = *s.get(argv[1])? else {
                return Err(HostError::Failed);
            };
            let SchemeVal::Str(txt) = s.get(argv[0])? else {
                return Err(HostError::Failed);
            };
            let mut chars: Vec<char> = txt.chars().collect();
            let start = if argv.len() >= 3 {
                s.as_int(argv[2])? as usize
            } else {
                0
            };
            let end = if argv.len() == 4 {
                s.as_int(argv[3])? as usize
            } else {
                chars.len()
            };
            if start > end || end > chars.len() {
                return Err(HostError::Failed);
            }
            for c in &mut chars[start..end] {
                *c = fill;
            }
            let updated: String = chars.into_iter().collect();
            if let Some(SchemeVal::Str(slot)) = s.heap.get_mut(argv[0] as usize) {
                *slot = updated;
            }
            VAL_VOID
        }
        P_STR_COPY_BANG => {
            if argv.len() < 3 || argv.len() > 5 {
                return Err(HostError::Failed);
            }
            let at = s.as_int(argv[1])? as usize;
            let src_chars: Vec<char> = match s.get(argv[2])? {
                SchemeVal::Str(t) => t.chars().collect(),
                _ => return Err(HostError::Failed),
            };
            let start = if argv.len() >= 4 {
                s.as_int(argv[3])? as usize
            } else {
                0
            };
            let end = if argv.len() == 5 {
                s.as_int(argv[4])? as usize
            } else {
                src_chars.len()
            };
            if start > end || end > src_chars.len() {
                return Err(HostError::Failed);
            }
            let mut dst_chars: Vec<char> = match s.get(argv[0])? {
                SchemeVal::Str(t) => t.chars().collect(),
                _ => return Err(HostError::Failed),
            };
            let count = end - start;
            if at + count > dst_chars.len() {
                return Err(HostError::Failed);
            }
            dst_chars[at..at + count].copy_from_slice(&src_chars[start..end]);
            let updated: String = dst_chars.into_iter().collect();
            if let Some(SchemeVal::Str(slot)) = s.heap.get_mut(argv[0] as usize) {
                *slot = updated;
            }
            VAL_VOID
        }
        P_STR_TO_VEC => {
            if argv.is_empty() || argv.len() > 3 {
                return Err(HostError::Failed);
            }
            let SchemeVal::Str(txt) = s.get(argv[0])? else {
                return Err(HostError::Failed);
            };
            let chars: Vec<char> = txt.chars().collect();
            let start = if argv.len() >= 2 {
                s.as_int(argv[1])? as usize
            } else {
                0
            };
            let end = if argv.len() == 3 {
                s.as_int(argv[2])? as usize
            } else {
                chars.len()
            };
            if start > end || end > chars.len() {
                return Err(HostError::Failed);
            }
            let handles: Vec<i64> = chars[start..end]
                .iter()
                .map(|&c| s.alloc(SchemeVal::Char(c)))
                .collect();
            s.alloc(SchemeVal::Vector(handles))
        }
        P_VEC_TO_STR => {
            if argv.is_empty() || argv.len() > 3 {
                return Err(HostError::Failed);
            }
            let elems: Vec<i64> = match s.get(argv[0])? {
                SchemeVal::Vector(v) => v.clone(),
                _ => return Err(HostError::Failed),
            };
            let start = if argv.len() >= 2 {
                s.as_int(argv[1])? as usize
            } else {
                0
            };
            let end = if argv.len() == 3 {
                s.as_int(argv[2])? as usize
            } else {
                elems.len()
            };
            if start > end || end > elems.len() {
                return Err(HostError::Failed);
            }
            let mut out_s = String::with_capacity(end - start);
            for &h in &elems[start..end] {
                let SchemeVal::Char(c) = *s.get(h)? else {
                    return Err(HostError::Failed);
                };
                out_s.push(c);
            }
            s.alloc(SchemeVal::Str(out_s))
        }
        // ---- 6.9 Bytevectors ----
        P_BV_P => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            bval(matches!(s.get(*a)?, SchemeVal::Bytevector(_)))
        }
        P_MAKE_BV => {
            if argv.is_empty() || argv.len() > 2 {
                return Err(HostError::Failed);
            }
            let k = s.as_int(argv[0])?;
            if k < 0 {
                return Err(HostError::Failed);
            }
            let fill = if argv.len() == 2 {
                let b = s.as_int(argv[1])?;
                if !(0..=255).contains(&b) {
                    return Err(HostError::Failed);
                }
                b as u8
            } else {
                0
            };
            s.alloc(SchemeVal::Bytevector(vec![fill; k as usize]))
        }
        P_BV => {
            let mut bytes = Vec::with_capacity(argv.len());
            for &a in &argv {
                let b = s.as_int(a)?;
                if !(0..=255).contains(&b) {
                    return Err(HostError::Failed);
                }
                bytes.push(b as u8);
            }
            s.alloc(SchemeVal::Bytevector(bytes))
        }
        P_BV_LEN => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let SchemeVal::Bytevector(bv) = s.get(*a)? else {
                return Err(HostError::Failed);
            };
            let n = bv.len() as i64;
            s.alloc(SchemeVal::Int(n))
        }
        P_BV_REF => {
            let [bv_h, k] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let idx = s.as_int(*k)?;
            let SchemeVal::Bytevector(bv) = s.get(*bv_h)? else {
                return Err(HostError::Failed);
            };
            let i = usize::try_from(idx).map_err(|_| HostError::Failed)?;
            let b = *bv.get(i).ok_or(HostError::Failed)?;
            s.alloc(SchemeVal::Int(i64::from(b)))
        }
        P_BV_SET => {
            let [bv_h, k, val_h] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let idx = s.as_int(*k)?;
            let val = s.as_int(*val_h)?;
            if !(0..=255).contains(&val) {
                return Err(HostError::Failed);
            }
            let i = usize::try_from(idx).map_err(|_| HostError::Failed)?;
            match s.heap.get_mut(*bv_h as usize) {
                Some(SchemeVal::Bytevector(bv)) if i < bv.len() => {
                    bv[i] = val as u8;
                    VAL_VOID
                }
                _ => return Err(HostError::Failed),
            }
        }
        P_BV_COPY => {
            if argv.is_empty() || argv.len() > 3 {
                return Err(HostError::Failed);
            }
            let SchemeVal::Bytevector(bv) = s.get(argv[0])? else {
                return Err(HostError::Failed);
            };
            let len = bv.len();
            let start = if argv.len() >= 2 {
                s.as_int(argv[1])? as usize
            } else {
                0
            };
            let end = if argv.len() == 3 {
                s.as_int(argv[2])? as usize
            } else {
                len
            };
            if start > end || end > len {
                return Err(HostError::Failed);
            }
            let slice = bv[start..end].to_vec();
            s.alloc(SchemeVal::Bytevector(slice))
        }
        P_BV_COPY_BANG => {
            if argv.len() < 3 || argv.len() > 5 {
                return Err(HostError::Failed);
            }
            let at = s.as_int(argv[1])? as usize;
            let src_bytes: Vec<u8> = match s.get(argv[2])? {
                SchemeVal::Bytevector(bv) => bv.clone(),
                _ => return Err(HostError::Failed),
            };
            let start = if argv.len() >= 4 {
                s.as_int(argv[3])? as usize
            } else {
                0
            };
            let end = if argv.len() == 5 {
                s.as_int(argv[4])? as usize
            } else {
                src_bytes.len()
            };
            if start > end || end > src_bytes.len() {
                return Err(HostError::Failed);
            }
            let count = end - start;
            match s.heap.get_mut(argv[0] as usize) {
                Some(SchemeVal::Bytevector(dst)) if at + count <= dst.len() => {
                    dst[at..at + count].copy_from_slice(&src_bytes[start..end]);
                    VAL_VOID
                }
                _ => return Err(HostError::Failed),
            }
        }
        P_BV_APPEND => {
            let mut out_bv = Vec::new();
            for &a in &argv {
                let SchemeVal::Bytevector(bv) = s.get(a)? else {
                    return Err(HostError::Failed);
                };
                out_bv.extend_from_slice(bv);
            }
            s.alloc(SchemeVal::Bytevector(out_bv))
        }
        P_UTF8_TO_STR => {
            if argv.is_empty() || argv.len() > 3 {
                return Err(HostError::Failed);
            }
            let SchemeVal::Bytevector(bv) = s.get(argv[0])? else {
                return Err(HostError::Failed);
            };
            let start = if argv.len() >= 2 {
                s.as_int(argv[1])? as usize
            } else {
                0
            };
            let end = if argv.len() == 3 {
                s.as_int(argv[2])? as usize
            } else {
                bv.len()
            };
            if start > end || end > bv.len() {
                return Err(HostError::Failed);
            }
            let txt = std::str::from_utf8(&bv[start..end])
                .map_err(|_| HostError::Failed)?
                .to_string();
            s.alloc(SchemeVal::Str(txt))
        }
        P_STR_TO_UTF8 => {
            if argv.is_empty() || argv.len() > 3 {
                return Err(HostError::Failed);
            }
            let SchemeVal::Str(txt) = s.get(argv[0])? else {
                return Err(HostError::Failed);
            };
            let chars: Vec<char> = txt.chars().collect();
            let start = if argv.len() >= 2 {
                s.as_int(argv[1])? as usize
            } else {
                0
            };
            let end = if argv.len() == 3 {
                s.as_int(argv[2])? as usize
            } else {
                chars.len()
            };
            if start > end || end > chars.len() {
                return Err(HostError::Failed);
            }
            let sub: String = chars[start..end].iter().collect();
            s.alloc(SchemeVal::Bytevector(sub.into_bytes()))
        }
        // ---- 6.2 Extra Math ----
        P_SQUARE => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            match s.as_num(*a)? {
                Num::Int(n) => s.alloc(SchemeVal::Int(n.wrapping_mul(n))),
                Num::Float(f) => s.alloc(SchemeVal::Float(f * f)),
            }
        }
        P_EXP | P_SIN | P_COS | P_TAN | P_ASIN | P_ACOS => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let x = s.as_num(*a)?.as_f64();
            let r = match *pid {
                P_EXP => x.exp(),
                P_SIN => x.sin(),
                P_COS => x.cos(),
                P_TAN => x.tan(),
                P_ASIN => x.asin(),
                P_ACOS => x.acos(),
                _ => unreachable!(),
            };
            s.alloc(SchemeVal::Float(r))
        }
        P_LOG => {
            if argv.is_empty() || argv.len() > 2 {
                return Err(HostError::Failed);
            }
            let x = s.as_num(argv[0])?.as_f64();
            let r = if argv.len() == 2 {
                x.log(s.as_num(argv[1])?.as_f64())
            } else {
                x.ln()
            };
            s.alloc(SchemeVal::Float(r))
        }
        P_ATAN => {
            if argv.is_empty() || argv.len() > 2 {
                return Err(HostError::Failed);
            }
            let r = if argv.len() == 2 {
                s.as_num(argv[0])?
                    .as_f64()
                    .atan2(s.as_num(argv[1])?.as_f64())
            } else {
                s.as_num(argv[0])?.as_f64().atan()
            };
            s.alloc(SchemeVal::Float(r))
        }
        P_UNPACK_VALUES => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            match s.get(*a)? {
                SchemeVal::Values(vs) => {
                    let cloned = vs.clone();
                    s.pack_list(&cloned, VAL_NIL)
                }
                _ => s.pack_list(&[*a], VAL_NIL),
            }
        }
        P_MAKE_PROMISE_BOX => {
            let [done_h, val_h] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let done = *done_h != VAL_FALSE;
            s.alloc(SchemeVal::Promise { done, val: *val_h })
        }
        P_PROMISE_P => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            bval(matches!(s.get(*a)?, SchemeVal::Promise { .. }))
        }
        P_PROMISE_DONE_P => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            match *s.get(*a)? {
                SchemeVal::Promise { done, .. } => bval(done),
                _ => return Err(HostError::Failed),
            }
        }
        P_PROMISE_VAL => {
            let [a] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            match *s.get(*a)? {
                SchemeVal::Promise { val, .. } => val,
                _ => return Err(HostError::Failed),
            }
        }
        P_PROMISE_SET => {
            let [p, done_h, val_h] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let done = *done_h != VAL_FALSE;
            match s.heap.get_mut(*p as usize) {
                Some(SchemeVal::Promise { done: d, val: v }) => {
                    *d = done;
                    *v = *val_h;
                    VAL_VOID
                }
                _ => return Err(HostError::Failed),
            }
        }
        P_MAKE_RECORD => {
            let (&tag, fields) = argv.split_first().ok_or(HostError::Failed)?;
            s.alloc(SchemeVal::Record {
                tag,
                fields: fields.to_vec(),
            })
        }
        P_RECORD_P => {
            let [tag, obj] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            bval(matches!(s.get(*obj)?, SchemeVal::Record { tag: t, .. } if t == tag))
        }
        P_RECORD_REF => {
            let [obj, idx_h] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let idx = usize::try_from(s.as_int(*idx_h)?).map_err(|_| HostError::Failed)?;
            match s.get(*obj)? {
                SchemeVal::Record { fields, .. } => *fields.get(idx).ok_or(HostError::Failed)?,
                _ => return Err(HostError::Failed),
            }
        }
        P_RECORD_SET => {
            let [obj, idx_h, val] = argv.as_slice() else {
                return Err(HostError::Failed);
            };
            let idx = usize::try_from(s.as_int(*idx_h)?).map_err(|_| HostError::Failed)?;
            match s.heap.get_mut(*obj as usize) {
                Some(SchemeVal::Record { fields, .. }) if idx < fields.len() => {
                    fields[idx] = *val;
                    VAL_VOID
                }
                _ => return Err(HostError::Failed),
            }
        }
        P_ERROR => return Err(HostError::Failed),
        _ => unreachable!("compiler only emits known primitive IDs"),
    };
    rets[0] = Value::I64(out);
    Ok(0)
}

pub fn build_host_functions<W: Write + 'static>() -> HostFunctions<SchemeHostState<W>> {
    let mut f = HostFunctions::new();
    f.register(
        SYM_INTERN,
        HostSig {
            args: vec![ValueType::Str],
            rets: vec![ValueType::I64],
        },
        h_intern,
    )
    .expect("intern");
    f.register(
        SYM_INT,
        HostSig {
            args: vec![ValueType::I64],
            rets: vec![ValueType::I64],
        },
        h_int,
    )
    .expect("int");
    f.register(
        SYM_FLOAT,
        HostSig {
            args: vec![ValueType::F64],
            rets: vec![ValueType::I64],
        },
        h_float,
    )
    .expect("float");
    f.register(
        SYM_STR,
        HostSig {
            args: vec![ValueType::Str],
            rets: vec![ValueType::I64],
        },
        h_str,
    )
    .expect("str");
    f.register(
        SYM_CHAR,
        HostSig {
            args: vec![ValueType::I64],
            rets: vec![ValueType::I64],
        },
        h_char,
    )
    .expect("char");
    f.register(
        SYM_BYTEVEC_FROM_LIST,
        HostSig {
            args: vec![ValueType::I64],
            rets: vec![ValueType::I64],
        },
        h_bytevec_from_list,
    )
    .expect("bytevec_from_list");
    f.register(
        SYM_CONS,
        HostSig {
            args: vec![ValueType::I64, ValueType::I64],
            rets: vec![ValueType::I64],
        },
        h_cons,
    )
    .expect("cons");
    f.register(
        SYM_APPEND2,
        HostSig {
            args: vec![ValueType::I64, ValueType::I64],
            rets: vec![ValueType::I64],
        },
        h_append2,
    )
    .expect("append2");
    f.register(
        SYM_LIST_TO_VEC,
        HostSig {
            args: vec![ValueType::I64],
            rets: vec![ValueType::I64],
        },
        h_list_to_vec,
    )
    .expect("list_to_vec");
    f.register(
        SYM_ENV_NEW,
        HostSig {
            args: vec![],
            rets: vec![ValueType::I64],
        },
        h_env_new,
    )
    .expect("env_new");
    f.register(
        SYM_ENV_DEFINE,
        HostSig {
            args: vec![ValueType::I64, ValueType::I64, ValueType::I64],
            rets: vec![],
        },
        h_env_define,
    )
    .expect("env_define");
    f.register(
        SYM_ENV_SET,
        HostSig {
            args: vec![ValueType::I64, ValueType::I64, ValueType::I64],
            rets: vec![],
        },
        h_env_set,
    )
    .expect("env_set");
    f.register(
        SYM_ENV_LOOKUP,
        HostSig {
            args: vec![ValueType::I64, ValueType::I64],
            rets: vec![ValueType::I64],
        },
        h_env_lookup,
    )
    .expect("env_lookup");
    f.register(
        SYM_ENV_BIND_PARAMS,
        HostSig {
            args: vec![
                ValueType::I64,
                ValueType::I64,
                ValueType::I64,
                ValueType::I64,
            ],
            rets: vec![ValueType::I64],
        },
        h_env_bind_params,
    )
    .expect("env_bind_params");
    f.register(
        SYM_MAKE_CLOSURE,
        HostSig {
            args: vec![ValueType::I64, ValueType::I64],
            rets: vec![ValueType::I64],
        },
        h_make_closure,
    )
    .expect("make_closure");
    f.register(
        SYM_CALL_DISPATCH,
        HostSig {
            args: vec![ValueType::I64],
            rets: vec![ValueType::I64, ValueType::I64],
        },
        h_call_dispatch,
    )
    .expect("call_dispatch");
    f.register(
        SYM_PRIM_APPLY,
        HostSig {
            args: vec![ValueType::I64, ValueType::I64],
            rets: vec![ValueType::I64],
        },
        h_prim_apply,
    )
    .expect("prim_apply");
    f.register(
        SYM_UNPACK_APPLY,
        HostSig {
            args: vec![ValueType::I64],
            rets: vec![ValueType::I64, ValueType::I64],
        },
        h_unpack_apply,
    )
    .expect("unpack_apply");
    f
}

pub type SchemeVm<W> = Vm<execution_tape::host_binding::BoundHost<SchemeHostState<W>>>;

/// Run a compiled R7RS-small Scheme tape and return `(vm, last_value_handle)`.
pub fn run_compiled<W: Write + 'static>(
    compiled: &CompiledScheme,
    entry: FuncId,
    state: SchemeHostState<W>,
    limits: Limits,
) -> Result<(SchemeVm<W>, i64), TrapInfo> {
    run_compiled_traced(compiled, entry, state, limits, TraceMask::NONE, None)
}

/// Execute a compiled Scheme program with an optional `execution_tape` `TraceSink`.
pub fn run_compiled_traced<W: Write + 'static>(
    compiled: &CompiledScheme,
    entry: FuncId,
    state: SchemeHostState<W>,
    limits: Limits,
    mask: TraceMask,
    sink: Option<&mut dyn execution_tape::trace::TraceSink>,
) -> Result<(SchemeVm<W>, i64), TrapInfo> {
    let funcs = build_host_functions::<W>();
    let verified = Arc::new(compiled.verified.clone());
    let bindings = funcs.bind(&verified).expect("Scheme host signatures match");
    let mut vm = Vm::new(bindings.with_state(state), limits);
    let unit = vm.install(verified).expect("install verified Scheme unit");
    let rets = vm.run(FuncRef::new(unit, entry), &[], mask, sink)?;
    let handle = match rets.first() {
        Some(Value::I64(h)) => *h,
        _ => unreachable!("verified return sig"),
    };
    Ok((vm, handle))
}

/// Convenience helper: parse, compile, and run R7RS-small Scheme source,
/// returning `(stdout, formatted_last_value)`.
pub fn run_source_captured(source: &str) -> Result<(String, String), Box<dyn std::error::Error>> {
    let datums = crate::parser::parse_program(source)?;
    let (compiled, entry) = crate::compiler::compile_program("inline.scm", source, &datums)?;
    let state = SchemeHostState::new(Vec::<u8>::new());
    let limits = Limits {
        fuel: 5_000_000,
        ..Limits::default()
    };
    let (vm, res) = run_compiled(&compiled, entry, state, limits)?;
    let val_str = vm.host().state().format_val(res, true);
    let out = String::from_utf8(vm.host().state().writer.clone())?;
    Ok((out, val_str))
}
