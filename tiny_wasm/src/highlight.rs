//! Syntax highlighting powered by `arbeto::Selectors` and `arbeto::highlight`.
//!
//! Returns a compact JSON array of non-overlapping `[start, end, scope]` UTF-16
//! (or byte? Wait: JavaScript strings index by UTF-16 code units, so we convert
//! byte offsets to UTF-16 code-unit offsets cleanly!) tuples so the browser UI
//! can slice `source.slice(start, end)` directly and style each token with
//! Solarized Light / Dark CSS custom properties!

use arbeto::{Selectors, SyntaxKind, highlight};
use std::sync::OnceLock;
use wasm_bindgen::prelude::*;

const BASIC_SELECTORS: &str = include_str!("../../tiny_basic/src/highlight.arbeto");
const FORTH_SELECTORS: &str = include_str!("../../tiny_forth/src/highlight.arbeto");
const LISP_SELECTORS: &str = include_str!("../../tiny_lisp/src/highlight.arbeto");
const LOGO_SELECTORS: &str = include_str!("../../tiny_logo/src/highlight.arbeto");
const SCHEME_SELECTORS: &str = include_str!("../../tiny_scheme/src/highlight.arbeto");
const TINY_C_SELECTORS: &str = include_str!("../../tiny_c/src/highlight.arbeto");

fn basic_selectors() -> &'static Selectors<'static> {
    static SEL: OnceLock<Selectors<'static>> = OnceLock::new();
    SEL.get_or_init(|| {
        let grammar = tiny_basic::parser::compiled_grammar();
        Selectors::highlights(grammar, &[("tiny_basic", BASIC_SELECTORS)])
            .expect("tiny_basic highlight selectors compile cleanly")
    })
}

fn forth_selectors() -> &'static Selectors<'static> {
    static SEL: OnceLock<Selectors<'static>> = OnceLock::new();
    SEL.get_or_init(|| {
        let grammar = tiny_forth::parser::compiled_grammar();
        Selectors::highlights(grammar, &[("tiny_forth", FORTH_SELECTORS)])
            .expect("tiny_forth highlight selectors compile cleanly")
            .with_fallback(|elem| match elem.kind {
                SyntaxKind::Trivia { .. }
                    if elem.text.contains('\\') || elem.text.contains('(') =>
                {
                    Some("comment")
                }
                _ => None,
            })
    })
}

fn classify_forth_word(word: &str) -> &'static str {
    if word.parse::<i64>().is_ok() {
        return "number";
    }
    if let Some(hex) = word.strip_prefix('$')
        && !hex.is_empty()
        && hex.chars().all(|c| c.is_ascii_hexdigit())
    {
        return "number";
    }
    match word.to_ascii_uppercase().as_str() {
        "EXIT" | "RECURSE" | "LEAVE" | "UNLOOP" | "ABORT" | "QUIT" => "keyword.control",
        "TRUE" | "FALSE" => "boolean",
        "+" | "-" | "*" | "/" | "MOD" | "/MOD" | "*/" | "*/MOD" | "1+" | "1-" | "2*" | "2/"
        | "=" | "<>" | "<" | ">" | "<=" | ">=" | "0=" | "0<" | "0>" | "U<" | "U>" | "AND"
        | "OR" | "XOR" | "INVERT" | "NEGATE" | "LSHIFT" | "RSHIFT" | "@" | "!" | "+!" | "C@"
        | "C!" | "2@" | "2!" => "operator",
        "DUP" | "DROP" | "SWAP" | "OVER" | "ROT" | "-ROT" | "NIP" | "TUCK" | "?DUP" | "2DUP"
        | "2DROP" | "2SWAP" | "2OVER" | "DEPTH" | "PICK" | "ROLL" | ">R" | "R>" | "R@" | "I"
        | "J" | "ABS" | "MIN" | "MAX" | "." | "U." | ".S" | "EMIT" | "CR" | "SPACE" | "SPACES"
        | "TYPE" | "KEY" | "BL" | "HERE" | "ALLOT" | "," | "C," | "CELLS" | "CELL+" | "CHAR+"
        | "CHARS" | "ALIGN" | "ALIGNED" | "FILL" | "MOVE" | "COUNT" | "EXECUTE" | "HEX"
        | "DECIMAL" | "BASE" | "STATE" => "function.builtin",
        _ => "variable",
    }
}

fn lisp_selectors() -> &'static Selectors<'static> {
    static SEL: OnceLock<Selectors<'static>> = OnceLock::new();
    SEL.get_or_init(|| {
        let grammar = tiny_lisp::parser::compiled_grammar();
        Selectors::highlights(grammar, &[("tiny_lisp", LISP_SELECTORS)])
            .expect("tiny_lisp highlight selectors compile cleanly")
            .with_fallback(|elem| match elem.kind {
                SyntaxKind::Trivia { .. } if elem.text.contains(';') => Some("comment"),
                SyntaxKind::Literal { .. } if elem.text == "'" => Some("operator"),
                _ => None,
            })
    })
}

fn logo_selectors() -> &'static Selectors<'static> {
    static SEL: OnceLock<Selectors<'static>> = OnceLock::new();
    SEL.get_or_init(|| {
        let grammar = tiny_logo::parser::compiled_grammar();
        Selectors::highlights(grammar, &[("tiny_logo", LOGO_SELECTORS)])
            .expect("tiny_logo highlight selectors compile cleanly")
            .with_fallback(|elem| match elem.kind {
                SyntaxKind::Trivia { .. } if elem.text.contains(';') => Some("comment"),
                SyntaxKind::Literal { .. } if matches!(elem.text, "+" | "-" | "*" | "/") => {
                    Some("operator")
                }
                SyntaxKind::Rule {
                    name: "bin-minus", ..
                } => Some("operator"),
                _ => None,
            })
    })
}

fn c_selectors() -> &'static Selectors<'static> {
    static SEL: OnceLock<Selectors<'static>> = OnceLock::new();
    SEL.get_or_init(|| {
        let grammar = tiny_c::parser::compiled_grammar();
        Selectors::highlights(grammar, &[("tiny_c", TINY_C_SELECTORS)])
            .expect("tiny_c highlight selectors compile cleanly")
            .with_fallback(|elem| match elem.kind {
                SyntaxKind::Trivia { .. }
                    if elem.text.contains("/*")
                        || elem.text.contains("//")
                        || elem.text.contains('#') =>
                {
                    Some("comment")
                }
                SyntaxKind::Literal { .. }
                    if matches!(
                        elem.text,
                        "&&" | "||" | "++" | "--" | "->" | "?" | ":" | "*"
                    ) =>
                {
                    Some("operator")
                }
                _ => None,
            })
    })
}

fn classify_c_ident(ident: &str) -> &'static str {
    match ident {
        "printf" | "puts" | "putchar" | "getchar" | "malloc" | "calloc" | "free" | "memcpy"
        | "memset" | "strlen" | "strcmp" | "strcpy" | "abs" | "exit" => "function.builtin",
        _ => "variable",
    }
}

fn emit_c_trivia_spans(
    base: usize,
    text: &str,
    byte_to_u16: &[usize],
    spans: &mut Vec<HighlightSpan>,
) {
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            let start = base + i;
            let mut end = i + 2;
            while end + 1 < bytes.len() && !(bytes[end] == b'*' && bytes[end + 1] == b'/') {
                end += 1;
            }
            end = (end + 2).min(bytes.len());
            spans.push(HighlightSpan {
                start: byte_to_u16[start],
                end: byte_to_u16[base + end],
                scope: "comment",
            });
            i = end;
            continue;
        }
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            let start = base + i;
            let mut end = i + 2;
            while end < bytes.len() && bytes[end] != b'\n' && bytes[end] != b'\n' {
                end += 1;
            }
            spans.push(HighlightSpan {
                start: byte_to_u16[start],
                end: byte_to_u16[base + end],
                scope: "comment",
            });
            i = end;
            continue;
        }
        if bytes[i] == b'#' {
            let start = base + i;
            let mut end = i + 1;
            while end < bytes.len() && bytes[end] != b'\n' && bytes[end] != b'\n' {
                end += 1;
            }
            spans.push(HighlightSpan {
                start: byte_to_u16[start],
                end: byte_to_u16[base + end],
                scope: "keyword",
            });
            i = end;
            continue;
        }
        i += 1;
    }
}

fn highlight_c(source: &str) -> Vec<HighlightSpan> {
    let grammar = tiny_c::parser::compiled_grammar();
    let selectors = c_selectors();
    let byte_to_u16 = byte_to_u16_table(source);
    let mut spans = Vec::new();
    let visit_root = |root: &str, out: &mut Vec<HighlightSpan>| -> bool {
        highlight::visit(grammar, root, source, 0, selectors, |elem, scope| {
            if elem.span.start >= elem.span.end {
                return;
            }
            if scope == "comment" && matches!(elem.kind, SyntaxKind::Trivia { .. }) {
                emit_c_trivia_spans(elem.span.start, elem.text, &byte_to_u16, out);
                return;
            }
            let refined = if scope == "variable" {
                classify_c_ident(elem.text)
            } else {
                scope
            };
            out.push(HighlightSpan {
                start: byte_to_u16[elem.span.start],
                end: byte_to_u16[elem.span.end],
                scope: refined,
            });
        })
        .is_ok()
    };
    if !visit_root("program", &mut spans) {
        spans.clear();
        if !visit_root("stmt", &mut spans) {
            spans.clear();
            let _ = visit_root("expr", &mut spans);
        }
    }
    spans
}

fn scheme_selectors() -> &'static Selectors<'static> {
    static SEL: OnceLock<Selectors<'static>> = OnceLock::new();
    SEL.get_or_init(|| {
        let grammar = tiny_scheme::parser::compiled_grammar();
        Selectors::highlights(grammar, &[("tiny_scheme", SCHEME_SELECTORS)])
            .expect("tiny_scheme highlight selectors compile cleanly")
            .with_fallback(|elem| match elem.kind {
                SyntaxKind::Trivia { .. }
                    if elem.text.contains(';') || elem.text.contains("#|") =>
                {
                    Some("comment")
                }
                SyntaxKind::Literal { .. }
                    if matches!(elem.text, "'" | "`" | "," | ",@" | "#(" | "#u8(") =>
                {
                    Some("operator")
                }
                _ if elem.text == "`" => Some("operator"),
                _ => None,
            })
    })
}

fn classify_scheme_symbol(sym: &str) -> &'static str {
    match sym {
        "define" | "define-values" | "define-record-type" | "define-syntax" | "let-syntax"
        | "letrec-syntax" | "syntax-rules" | "lambda" | "case-lambda" | "let" | "let*"
        | "letrec" | "letrec*" | "let-values" | "let*-values" | "set!" | "if" | "cond" | "else"
        | "=>" | "case" | "when" | "unless" | "begin" | "and" | "or" | "do" | "quote"
        | "quasiquote" | "unquote" | "unquote-splicing" | "delay" | "delay-force"
        | "parameterize" | "guard" | "import" | "library" | "export" | "include" | "include-ci"
        | "cond-expand" => "keyword.control",
        "+" | "-" | "*" | "/" | "=" | "<" | ">" | "<=" | ">=" => "operator",
        "apply"
        | "eval"
        | "environment"
        | "null-environment"
        | "values"
        | "call-with-values"
        | "call-with-current-continuation"
        | "call/cc"
        | "dynamic-wind"
        | "make-promise"
        | "promise?"
        | "force"
        | "make-parameter"
        | "with-exception-handler"
        | "raise"
        | "raise-continuable"
        | "error"
        | "error-object?"
        | "error-object-message"
        | "error-object-irritants"
        | "read-error?"
        | "file-error?"
        | "not"
        | "boolean?"
        | "boolean=?"
        | "eq?"
        | "eqv?"
        | "equal?"
        | "pair?"
        | "cons"
        | "car"
        | "cdr"
        | "set-car!"
        | "set-cdr!"
        | "caar"
        | "cadr"
        | "cdar"
        | "cddr"
        | "caddr"
        | "null?"
        | "list?"
        | "make-list"
        | "list"
        | "length"
        | "append"
        | "reverse"
        | "list-tail"
        | "list-ref"
        | "list-set!"
        | "list-copy"
        | "memq"
        | "memv"
        | "member"
        | "assq"
        | "assv"
        | "assoc"
        | "map"
        | "for-each"
        | "symbol?"
        | "symbol=?"
        | "symbol->string"
        | "string->symbol"
        | "number?"
        | "complex?"
        | "real?"
        | "rational?"
        | "integer?"
        | "exact?"
        | "inexact?"
        | "exact-integer?"
        | "finite?"
        | "infinite?"
        | "nan?"
        | "zero?"
        | "positive?"
        | "negative?"
        | "odd?"
        | "even?"
        | "max"
        | "min"
        | "abs"
        | "quotient"
        | "remainder"
        | "modulo"
        | "floor/"
        | "floor-quotient"
        | "floor-remainder"
        | "truncate/"
        | "truncate-quotient"
        | "truncate-remainder"
        | "gcd"
        | "lcm"
        | "numerator"
        | "denominator"
        | "floor"
        | "ceiling"
        | "truncate"
        | "round"
        | "rationalize"
        | "square"
        | "exact-integer-sqrt"
        | "expt"
        | "sqrt"
        | "exp"
        | "log"
        | "sin"
        | "cos"
        | "tan"
        | "asin"
        | "acos"
        | "atan"
        | "make-rectangular"
        | "make-polar"
        | "real-part"
        | "imag-part"
        | "magnitude"
        | "angle"
        | "exact"
        | "inexact"
        | "number->string"
        | "string->number"
        | "char?"
        | "char=?"
        | "char<?"
        | "char>?"
        | "char<=?"
        | "char>=?"
        | "char-ci=?"
        | "char-ci<?"
        | "char-ci>?"
        | "char-ci<=?"
        | "char-ci>=?"
        | "char-alphabetic?"
        | "char-numeric?"
        | "char-whitespace?"
        | "char-upper-case?"
        | "char-lower-case?"
        | "digit-value"
        | "char->integer"
        | "integer->char"
        | "char-upcase"
        | "char-downcase"
        | "char-foldcase"
        | "string?"
        | "make-string"
        | "string"
        | "string-length"
        | "string-ref"
        | "string-set!"
        | "string=?"
        | "string-ci=?"
        | "string<?"
        | "string>?"
        | "string<=?"
        | "string>=?"
        | "string-ci<?"
        | "string-ci>?"
        | "string-ci<=?"
        | "string-ci>=?"
        | "string-upcase"
        | "string-downcase"
        | "string-foldcase"
        | "substring"
        | "string-append"
        | "string->list"
        | "list->string"
        | "string-copy"
        | "string-copy!"
        | "string-fill!"
        | "string-map"
        | "string-for-each"
        | "string->vector"
        | "vector->string"
        | "vector?"
        | "make-vector"
        | "vector"
        | "vector-length"
        | "vector-ref"
        | "vector-set!"
        | "vector->list"
        | "list->vector"
        | "vector-copy"
        | "vector-copy!"
        | "vector-append"
        | "vector-fill!"
        | "vector-map"
        | "vector-for-each"
        | "bytevector?"
        | "make-bytevector"
        | "bytevector"
        | "bytevector-length"
        | "bytevector-u8-ref"
        | "bytevector-u8-set!"
        | "bytevector-copy"
        | "bytevector-copy!"
        | "bytevector-append"
        | "utf8->string"
        | "string->utf8"
        | "procedure?"
        | "port?"
        | "input-port?"
        | "output-port?"
        | "textual-port?"
        | "binary-port?"
        | "input-port-open?"
        | "output-port-open?"
        | "current-input-port"
        | "current-output-port"
        | "current-error-port"
        | "open-input-string"
        | "open-output-string"
        | "get-output-string"
        | "open-input-bytevector"
        | "open-output-bytevector"
        | "get-output-bytevector"
        | "close-port"
        | "close-input-port"
        | "close-output-port"
        | "eof-object"
        | "eof-object?"
        | "char-ready?"
        | "u8-ready?"
        | "read"
        | "read-char"
        | "peek-char"
        | "read-line"
        | "read-string"
        | "read-u8"
        | "peek-u8"
        | "read-bytevector"
        | "read-bytevector!"
        | "write"
        | "write-shared"
        | "write-simple"
        | "display"
        | "newline"
        | "write-char"
        | "write-string"
        | "write-u8"
        | "write-bytevector"
        | "flush-output-port"
        | "file-exists?"
        | "delete-file"
        | "open-input-file"
        | "get-environment-variable"
        | "get-environment-variables"
        | "command-line"
        | "current-second"
        | "current-jiffy"
        | "jiffies-per-second"
        | "features" => "function.builtin",
        _ => "variable",
    }
}

fn byte_to_u16_table(source: &str) -> Vec<usize> {
    let mut table = vec![0usize; source.len() + 1];
    let mut u16_pos = 0usize;
    for (byte_idx, ch) in source.char_indices() {
        table[byte_idx] = u16_pos;
        u16_pos += ch.len_utf16();
    }
    table[source.len()] = u16_pos;
    table
}

fn classify_lisp_symbol(sym: &str) -> &'static str {
    match sym.to_ascii_uppercase().as_str() {
        "DEFUN" | "DEFINE" | "LAMBDA" | "LABEL" | "COND" | "QUOTE" | "AND" | "OR" | "SETQ"
        | "LET" | "IF" | "PROGN" | "PROG" | "GO" | "RETURN" => "keyword.control",
        "T" | "NIL" => "boolean",
        "CAR" | "CDR" | "CAAR" | "CADR" | "CDAR" | "CDDR" | "CADDR" | "CONS" | "ATOM" | "EQ"
        | "EQUAL" | "NULL" | "NOT" | "LIST" | "APPEND" | "REVERSE" | "LENGTH" | "ASSOC"
        | "MEMBER" | "PLUS" | "MINUS" | "TIMES" | "QUOTIENT" | "REMAINDER" | "ADD1" | "SUB1"
        | "LESSP" | "GREATERP" | "ZEROP" | "NUMBERP" | "PRINT" | "TERPRI" | "APPLY" | "EVAL"
        | "MAPCAR" => "function.builtin",
        _ => "variable",
    }
}

/// A single non-overlapping highlight span in UTF-16 code-unit coordinates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighlightSpan {
    pub start: usize,
    pub end: usize,
    pub scope: &'static str,
}

/// Highlight `source` for `language` into UTF-16 `[start, end, scope]` spans.
pub fn highlight_spans(language: &str, source: &str) -> Vec<HighlightSpan> {
    match language.trim().to_ascii_lowercase().as_str() {
        "basic" | "tiny_basic" => highlight_basic(source),
        "forth" | "tiny_forth" => highlight_forth(source),
        "lisp" | "tiny_lisp" => highlight_lisp(source),
        "logo" | "tiny_logo" => highlight_logo(source),
        "scheme" | "tiny_scheme" => highlight_scheme(source),
        "c" | "c89" | "tiny_c" => highlight_c(source),
        _ => Vec::new(),
    }
}

fn emit_forth_comment_spans(
    base: usize,
    text: &str,
    byte_to_u16: &[usize],
    spans: &mut Vec<HighlightSpan>,
) {
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\\' && (i + 1 == bytes.len() || bytes[i + 1].is_ascii_whitespace()) {
            let start = base + i;
            let mut end = i + 1;
            while end < bytes.len() && bytes[end] != b'\n' && bytes[end] != b'\r' {
                end += 1;
            }
            spans.push(HighlightSpan {
                start: byte_to_u16[start],
                end: byte_to_u16[base + end],
                scope: "comment",
            });
            i = end;
            continue;
        }
        if bytes[i] == b'(' && i + 1 < bytes.len() && bytes[i + 1].is_ascii_whitespace() {
            let start = base + i;
            let mut end = i + 2;
            while end < bytes.len() && bytes[end] != b')' {
                end += 1;
            }
            if end < bytes.len() && bytes[end] == b')' {
                end += 1;
            }
            spans.push(HighlightSpan {
                start: byte_to_u16[start],
                end: byte_to_u16[base + end],
                scope: "comment",
            });
            i = end;
            continue;
        }
        i += 1;
    }
}

fn highlight_forth(source: &str) -> Vec<HighlightSpan> {
    let grammar = tiny_forth::parser::compiled_grammar();
    let selectors = forth_selectors();
    let byte_to_u16 = byte_to_u16_table(source);
    let mut spans = Vec::new();
    let _ = highlight::visit(grammar, "program", source, 0, selectors, |elem, scope| {
        if elem.span.start >= elem.span.end {
            return;
        }
        if scope == "comment" {
            emit_forth_comment_spans(elem.span.start, elem.text, &byte_to_u16, &mut spans);
            return;
        }
        let refined = if scope == "identifier" {
            classify_forth_word(elem.text)
        } else {
            scope
        };
        spans.push(HighlightSpan {
            start: byte_to_u16[elem.span.start],
            end: byte_to_u16[elem.span.end],
            scope: refined,
        });
    });
    spans
}

fn emit_semicolon_comment_spans(
    base: usize,
    text: &str,
    byte_to_u16: &[usize],
    spans: &mut Vec<HighlightSpan>,
) {
    let mut off = 0usize;
    for raw_line in text.split_inclusive('\n') {
        let line = raw_line.trim_end_matches(['\r', '\n']);
        if let Some(semi) = line.find(';') {
            let s_byte = base + off + semi;
            let e_byte = base + off + line.len();
            spans.push(HighlightSpan {
                start: byte_to_u16[s_byte],
                end: byte_to_u16[e_byte],
                scope: "comment",
            });
        }
        off += raw_line.len();
    }
}

fn highlight_logo(source: &str) -> Vec<HighlightSpan> {
    let grammar = tiny_logo::parser::compiled_grammar();
    let selectors = logo_selectors();
    let byte_to_u16 = byte_to_u16_table(source);
    let mut spans = Vec::new();
    let _ = highlight::visit(grammar, "program", source, 0, selectors, |elem, scope| {
        if elem.span.start >= elem.span.end {
            return;
        }
        if scope == "comment" {
            emit_semicolon_comment_spans(elem.span.start, elem.text, &byte_to_u16, &mut spans);
            return;
        }
        if scope == "operator" {
            // `bin-minus` includes surrounding spaces (` - `), so trim to the `-` itself.
            let trimmed = elem.text.trim();
            if let Some(rel) = elem.text.find(trimmed) {
                let s = elem.span.start + rel;
                let e = s + trimmed.len();
                spans.push(HighlightSpan {
                    start: byte_to_u16[s],
                    end: byte_to_u16[e],
                    scope,
                });
            }
            return;
        }
        spans.push(HighlightSpan {
            start: byte_to_u16[elem.span.start],
            end: byte_to_u16[elem.span.end],
            scope,
        });
    });
    spans
}

fn emit_scheme_comment_spans(
    base: usize,
    text: &str,
    byte_to_u16: &[usize],
    spans: &mut Vec<HighlightSpan>,
) {
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b';' {
            let start = base + i;
            let mut end = i + 1;
            while end < bytes.len() && bytes[end] != b'\n' && bytes[end] != b'\r' {
                end += 1;
            }
            spans.push(HighlightSpan {
                start: byte_to_u16[start],
                end: byte_to_u16[base + end],
                scope: "comment",
            });
            i = end;
            continue;
        }
        if bytes[i] == b'#' && i + 1 < bytes.len() && bytes[i + 1] == b'|' {
            let start = base + i;
            let mut depth = 1usize;
            let mut end = i + 2;
            while end < bytes.len() && depth > 0 {
                if bytes[end] == b'#' && end + 1 < bytes.len() && bytes[end + 1] == b'|' {
                    depth += 1;
                    end += 2;
                } else if bytes[end] == b'|' && end + 1 < bytes.len() && bytes[end + 1] == b'#' {
                    depth -= 1;
                    end += 2;
                } else {
                    end += 1;
                }
            }
            spans.push(HighlightSpan {
                start: byte_to_u16[start],
                end: byte_to_u16[base + end],
                scope: "comment",
            });
            i = end;
            continue;
        }
        i += 1;
    }
}

fn highlight_scheme(source: &str) -> Vec<HighlightSpan> {
    let grammar = tiny_scheme::parser::compiled_grammar();
    let selectors = scheme_selectors();
    let byte_to_u16 = byte_to_u16_table(source);
    let mut spans = Vec::new();
    let _ = highlight::visit(grammar, "program", source, 0, selectors, |elem, scope| {
        if elem.span.start >= elem.span.end {
            return;
        }
        if scope == "comment" {
            emit_scheme_comment_spans(elem.span.start, elem.text, &byte_to_u16, &mut spans);
            return;
        }
        let refined = if scope == "identifier" {
            classify_scheme_symbol(elem.text)
        } else {
            scope
        };
        spans.push(HighlightSpan {
            start: byte_to_u16[elem.span.start],
            end: byte_to_u16[elem.span.end],
            scope: refined,
        });
    });
    spans
}

fn highlight_lisp(source: &str) -> Vec<HighlightSpan> {
    let grammar = tiny_lisp::parser::compiled_grammar();
    let selectors = lisp_selectors();
    let byte_to_u16 = byte_to_u16_table(source);
    let mut spans = Vec::new();
    let _ = highlight::visit(grammar, "program", source, 0, selectors, |elem, scope| {
        if elem.span.start >= elem.span.end {
            return;
        }
        if scope == "comment" {
            emit_semicolon_comment_spans(elem.span.start, elem.text, &byte_to_u16, &mut spans);
            return;
        }
        let refined = if scope == "identifier" {
            classify_lisp_symbol(elem.text)
        } else {
            scope
        };
        spans.push(HighlightSpan {
            start: byte_to_u16[elem.span.start],
            end: byte_to_u16[elem.span.end],
            scope: refined,
        });
    });
    spans
}

fn highlight_basic(source: &str) -> Vec<HighlightSpan> {
    let grammar = tiny_basic::parser::compiled_grammar();
    let selectors = basic_selectors();

    let byte_to_u16 = byte_to_u16_table(source);

    let mut spans = Vec::new();
    let mut line_offset = 0usize;

    for raw_line in source.split_inclusive('\n') {
        let line = raw_line.trim_end_matches(['\r', '\n']);
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            let leading_ws = line.len() - line.trim_start().len();
            let start_offset = line_offset + leading_ws;
            let trimmed_start = &line[leading_ws..];
            // Try numbered BASIC `line` first; fall back to unnumbered `stmt-list` for REPL commands!
            let mut line_spans = Vec::new();
            let ok = highlight::visit(
                grammar,
                "line",
                trimmed_start,
                start_offset,
                selectors,
                |elem, scope| {
                    if elem.span.start < elem.span.end {
                        line_spans.push(HighlightSpan {
                            start: byte_to_u16[elem.span.start],
                            end: byte_to_u16[elem.span.end],
                            scope,
                        });
                    }
                },
            )
            .is_ok();

            if !ok {
                line_spans.clear();
                let upper = trimmed.to_ascii_uppercase();
                if matches!(upper.as_str(), "RUN" | "LIST" | "CLEAR" | "NEW") {
                    let end = start_offset + trimmed.len();
                    line_spans.push(HighlightSpan {
                        start: byte_to_u16[start_offset],
                        end: byte_to_u16[end],
                        scope: "keyword.control",
                    });
                } else {
                    let _ = highlight::visit(
                        grammar,
                        "stmt-list",
                        trimmed_start,
                        start_offset,
                        selectors,
                        |elem, scope| {
                            if elem.span.start < elem.span.end {
                                line_spans.push(HighlightSpan {
                                    start: byte_to_u16[elem.span.start],
                                    end: byte_to_u16[elem.span.end],
                                    scope,
                                });
                            }
                        },
                    );
                }
            }
            spans.extend(line_spans);
        }
        line_offset += raw_line.len();
    }

    spans
}

/// Exported to JS: returns a JSON array `[[start, end, "scope"], ...]` of UTF-16 spans.
#[wasm_bindgen]
pub fn highlight_source(language: &str, source: &str) -> String {
    let spans = highlight_spans(language, source);
    let mut out = String::with_capacity(spans.len() * 24 + 2);
    out.push('[');
    for (i, sp) in spans.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&format!("[{},{},\"{}\"]", sp.start, sp.end, sp.scope));
    }
    out.push(']');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlights_basic_program_and_repl_lines() {
        let src =
            "10 REM Fibonacci\n20 LET A = 0\n30 PRINT \"HI\", A + 1\n40 IF A < 10 THEN GOTO 20\n";
        let spans = highlight_spans("basic", src);
        let tagged: Vec<(&str, &str)> = spans
            .iter()
            .map(|s| (&src[s.start..s.end], s.scope))
            .collect();
        assert!(tagged.contains(&("10", "label")));
        assert!(tagged.contains(&("REM Fibonacci", "comment")));
        assert!(tagged.contains(&("LET", "keyword")));
        assert!(tagged.contains(&("A", "variable")));
        assert!(tagged.contains(&("0", "number")));
        assert!(tagged.contains(&("PRINT", "keyword")));
        assert!(tagged.contains(&("\"HI\"", "string")));
        assert!(tagged.contains(&("<", "operator")));
        assert!(tagged.contains(&("GOTO", "keyword.control")));

        // Immediate unnumbered REPL line + REPL command
        let imm = highlight_spans("basic", "PRINT RND(10)");
        assert!(imm.iter().any(|s| s.scope == "keyword"));
        assert!(imm.iter().any(|s| s.scope == "function.builtin"));
        assert!(imm.iter().any(|s| s.scope == "number"));

        let cmd = highlight_spans("basic", "RUN");
        assert_eq!(cmd.len(), 1);
        assert_eq!(cmd[0].scope, "keyword.control");

        // JSON serialization
        let json = highlight_source("basic", "10 PRINT 42");
        assert!(json.contains("\"label\""));
        assert!(json.contains("\"keyword\""));
        assert!(json.contains("\"number\""));

        // Unknown languages return empty
        assert!(highlight_spans("unknown", "1 + 2").is_empty());
    }

    #[test]
    fn highlights_lisp_1960_comments_special_forms_builtins_and_atoms() {
        let src = "; McCarthy 1960\n(DEFUN FF (X)\n  (COND ((ATOM X) X)\n        (T (FF (CAR '(A . 42))))))\n";
        let spans = highlight_spans("lisp", src);
        let tagged: Vec<(&str, &str)> = spans
            .iter()
            .map(|s| (&src[s.start..s.end], s.scope))
            .collect();
        assert!(tagged.contains(&("; McCarthy 1960", "comment")));
        assert!(tagged.contains(&("DEFUN", "keyword.control")));
        assert!(tagged.contains(&("FF", "variable")));
        assert!(tagged.contains(&("COND", "keyword.control")));
        assert!(tagged.contains(&("ATOM", "function.builtin")));
        assert!(tagged.contains(&("T", "boolean")));
        assert!(tagged.contains(&("CAR", "function.builtin")));
        assert!(tagged.contains(&("'", "operator")));
        assert!(tagged.contains(&(".", "operator")));
        assert!(tagged.contains(&("42", "number")));

        // Full classic_1960.lisp example highlights cleanly
        let classic = crate::example_source("lisp", "classic_1960");
        assert!(highlight_spans("lisp", &classic).len() > 80);
    }

    #[test]
    fn highlights_forth_comments_defs_control_flow_strings_and_words() {
        let src = "\\ Demo\n: SQ ( n -- n^2 ) DUP * ;\n.\" hi\" 7 SQ . CR\n";
        let spans = highlight_spans("forth", src);
        let tagged: Vec<(&str, &str)> = spans
            .iter()
            .map(|s| (&src[s.start..s.end], s.scope))
            .collect();
        assert!(tagged.contains(&("\\ Demo", "comment")));
        assert!(tagged.contains(&(":", "keyword.control")));
        assert!(tagged.contains(&("SQ", "function.declaration")));
        assert!(tagged.contains(&("( n -- n^2 )", "comment")));
        assert!(tagged.contains(&("DUP", "function.builtin")));
        assert!(tagged.contains(&("*", "operator")));
        assert!(tagged.contains(&(";", "keyword.control")));
        assert!(tagged.contains(&(".\" hi\"", "string")));
        assert!(tagged.contains(&("7", "number")));

        let fib = crate::example_source("forth", "fibonacci");
        assert!(highlight_spans("forth", &fib).len() > 40);
    }

    #[test]
    fn highlights_logo_comments_procs_turtle_commands_vars_and_ops() {
        let src = "; Snowflake
TO KOCH :len :depth
  IFELSE :depth = 0 [
    FD :len
  ] [
    KOCH :len / 3 :depth - 1
  ]
END
SETPENCOLOR \"blue
REPEAT 3 [ KOCH 480 4 RT 120 ]
";
        let spans = highlight_spans("logo", src);
        let tagged: Vec<(&str, &str)> = spans
            .iter()
            .map(|s| (&src[s.start..s.end], s.scope))
            .collect();
        assert!(tagged.contains(&("; Snowflake", "comment")), "{tagged:?}");
        assert!(tagged.contains(&("TO", "keyword.control")), "{tagged:?}");
        assert!(
            tagged.contains(&("KOCH", "function.declaration")),
            "{tagged:?}"
        );
        assert!(
            tagged.contains(&(":len", "variable.declaration")),
            "{tagged:?}"
        );
        assert!(
            tagged.contains(&(":depth", "variable.declaration")),
            "{tagged:?}"
        );
        assert!(
            tagged.contains(&("IFELSE", "keyword.control")),
            "{tagged:?}"
        );
        assert!(tagged.contains(&(":depth", "variable")), "{tagged:?}");
        assert!(tagged.contains(&("=", "operator")), "{tagged:?}");
        assert!(tagged.contains(&("0", "number")), "{tagged:?}");
        assert!(tagged.contains(&("FD", "function.builtin")), "{tagged:?}");
        assert!(tagged.contains(&(":len", "variable")), "{tagged:?}");
        assert!(tagged.contains(&("KOCH", "function")), "{tagged:?}");
        assert!(tagged.contains(&("/", "operator")), "{tagged:?}");
        assert!(tagged.contains(&("-", "operator")), "{tagged:?}");
        assert!(tagged.contains(&("END", "keyword.control")), "{tagged:?}");
        assert!(
            tagged.contains(&("SETPENCOLOR", "function.builtin")),
            "{tagged:?}"
        );
        assert!(tagged.contains(&("\"blue", "string")), "{tagged:?}");
        assert!(
            tagged.contains(&("REPEAT", "keyword.control")),
            "{tagged:?}"
        );
        assert!(tagged.contains(&("RT", "function.builtin")), "{tagged:?}");

        // Also check MAKE, PRINT string-list, negative numbers, and reporters
        let extra = "MAKE \"n -10\nPRINT [hello world]\nFD XCOR + SIN 90\n";
        let extra_spans = highlight_spans("logo", extra);
        let extra_tagged: Vec<(&str, &str)> = extra_spans
            .iter()
            .map(|s| (&extra[s.start..s.end], s.scope))
            .collect();
        assert!(
            extra_tagged.contains(&("MAKE", "keyword")),
            "{extra_tagged:?}"
        );
        assert!(
            extra_tagged.contains(&("\"n", "string")),
            "{extra_tagged:?}"
        );
        assert!(
            extra_tagged.contains(&("-", "operator")),
            "{extra_tagged:?}"
        );
        assert!(extra_tagged.contains(&("10", "number")), "{extra_tagged:?}");
        assert!(
            extra_tagged.contains(&("PRINT", "keyword")),
            "{extra_tagged:?}"
        );
        assert!(
            extra_tagged.contains(&("[hello world]", "string")),
            "{extra_tagged:?}"
        );
        assert!(
            extra_tagged.contains(&("XCOR", "function.builtin")),
            "{extra_tagged:?}"
        );
        assert!(
            extra_tagged.contains(&("+", "operator")),
            "{extra_tagged:?}"
        );
        assert!(
            extra_tagged.contains(&("SIN", "function.builtin")),
            "{extra_tagged:?}"
        );

        for ex in ["spirograph", "koch", "tree", "polyspi"] {
            let src = crate::example_source("logo", ex);
            let ex_spans = highlight_spans("logo", &src);
            assert!(
                ex_spans.len() > 20,
                "expected highlights for logo example {ex}"
            );
            for w in ex_spans.windows(2) {
                assert!(
                    w[0].end <= w[1].start,
                    "overlapping or unsorted spans in {ex}: {:?} vs {:?}",
                    w[0],
                    w[1]
                );
            }
        }
    }

    #[test]
    fn highlights_scheme_r7rs_comments_forms_literals_and_builtins() {
        let src = "; Line comment\n#| nested #| block |# comment |#\n(define (triple x) (* 3 x))\n(let ((ok #true) (ch #\\space) (v #(1 2.5 #x10)) (s \"hi\"))\n  (display `(,ok ,@'(a . b))))\n";
        let spans = highlight_spans("scheme", src);
        let tagged: Vec<(&str, &str)> = spans
            .iter()
            .map(|s| (&src[s.start..s.end], s.scope))
            .collect();
        assert!(
            tagged.contains(&("; Line comment", "comment")),
            "{tagged:?}"
        );
        assert!(
            tagged.contains(&("#| nested #| block |# comment |#", "comment")),
            "{tagged:?}"
        );
        assert!(
            tagged.contains(&("define", "keyword.control")),
            "{tagged:?}"
        );
        assert!(tagged.contains(&("triple", "variable")), "{tagged:?}");
        assert!(tagged.contains(&("*", "operator")), "{tagged:?}");
        assert!(tagged.contains(&("let", "keyword.control")), "{tagged:?}");
        assert!(tagged.contains(&("#true", "boolean")), "{tagged:?}");
        assert!(tagged.contains(&("#\\space", "character")), "{tagged:?}");
        assert!(tagged.contains(&("#(", "operator")), "{tagged:?}");
        assert!(tagged.contains(&("1", "number")), "{tagged:?}");
        assert!(tagged.contains(&("2.5", "number")), "{tagged:?}");
        assert!(tagged.contains(&("#x10", "number")), "{tagged:?}");
        assert!(tagged.contains(&("\"hi\"", "string")), "{tagged:?}");
        assert!(
            tagged.contains(&("display", "function.builtin")),
            "{tagged:?}"
        );
        assert!(tagged.contains(&("`", "operator")), "{tagged:?}");
        assert!(tagged.contains(&(",", "operator")), "{tagged:?}");
        assert!(tagged.contains(&(",@", "operator")), "{tagged:?}");
        assert!(tagged.contains(&("'", "operator")), "{tagged:?}");
        assert!(tagged.contains(&(".", "operator")), "{tagged:?}");

        let sicp = crate::example_source("scheme", "sicp_demo");
        let sicp_spans = highlight_spans("scheme", &sicp);
        assert!(sicp_spans.len() > 60);
        for w in sicp_spans.windows(2) {
            assert!(
                w[0].end <= w[1].start,
                "overlapping or unsorted spans in sicp_demo: {:?} vs {:?}",
                w[0],
                w[1]
            );
        }
    }

    #[test]
    fn highlights_c89_comments_preproc_keywords_decls_builtins_and_literals() {
        let src = "/* demo */\n#include <stdio.h>\nint sq(int x) { return x * x; }\nint main(void) { printf(\"hi %d\\n\", sq(7)); return 0; }\n";
        let spans = highlight_spans("c", src);
        let tagged: Vec<(&str, &str)> = spans
            .iter()
            .map(|s| (&src[s.start..s.end], s.scope))
            .collect();
        assert!(tagged.contains(&("/* demo */", "comment")), "{tagged:?}");
        assert!(
            tagged.contains(&("#include <stdio.h>", "keyword")),
            "{tagged:?}"
        );
        assert!(tagged.contains(&("int", "keyword")), "{tagged:?}");
        assert!(
            tagged.contains(&("sq", "function.declaration")),
            "{tagged:?}"
        );
        assert!(
            tagged.contains(&("x", "variable.declaration")),
            "{tagged:?}"
        );
        assert!(
            tagged.contains(&("return", "keyword.control")),
            "{tagged:?}"
        );
        assert!(tagged.contains(&("*", "operator")), "{tagged:?}");
        assert!(
            tagged.contains(&("printf", "function.builtin")),
            "{tagged:?}"
        );
        assert!(tagged.contains(&("\"hi %d\\n\"", "string")), "{tagged:?}");
        assert!(tagged.contains(&("7", "number")), "{tagged:?}");

        // Also highlight REPL one-liner expressions
        let expr_spans = highlight_spans("c", "fact(10) + 1");
        assert!(
            expr_spans.iter().any(|s| s.scope == "number"),
            "{expr_spans:?}"
        );
        assert!(
            expr_spans.iter().any(|s| s.scope == "operator"),
            "{expr_spans:?}"
        );

        for ex in ["fibonacci", "quicksort"] {
            let ex_src = crate::example_source("c", ex);
            let ex_spans = highlight_spans("c", &ex_src);
            assert!(
                ex_spans.len() > 30,
                "expected highlights for c example {ex}"
            );
            for w in ex_spans.windows(2) {
                assert!(
                    w[0].end <= w[1].start,
                    "overlapping or unsorted spans in {ex}: {:?} vs {:?}",
                    w[0],
                    w[1]
                );
            }
        }
    }
}
