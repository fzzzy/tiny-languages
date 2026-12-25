//! Syntax highlighting powered by `arbeto::Selectors` and `arbeto::highlight`.
//!
//! Returns a compact JSON array of non-overlapping `[start, end, scope]` UTF-16
//! (or byte? Wait: JavaScript strings index by UTF-16 code units, so we convert
//! byte offsets to UTF-16 code-unit offsets cleanly!) tuples so the browser UI
//! can slice `source.slice(start, end)` directly and style each token with
//! Solarized Light / Dark CSS custom properties!

use arbeto::{Selectors, highlight};
use std::sync::OnceLock;
use wasm_bindgen::prelude::*;

const BASIC_SELECTORS: &str = include_str!("../../tiny_basic/src/highlight.arbeto");

fn basic_selectors() -> &'static Selectors<'static> {
    static SEL: OnceLock<Selectors<'static>> = OnceLock::new();
    SEL.get_or_init(|| {
        let grammar = tiny_basic::parser::compiled_grammar();
        Selectors::highlights(grammar, &[("tiny_basic", BASIC_SELECTORS)])
            .expect("tiny_basic highlight selectors compile cleanly")
    })
}

/// A single non-overlapping highlight span in UTF-16 code-unit coordinates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighlightSpan {
    pub start: usize,
    pub end: usize,
    pub scope: &'static str,
}

/// Highlight `source` for `language` into UTF-16 `[start, end, scope]` spans.
/// Currently implemented for `"basic"` using `tiny_basic/src/highlight.arbeto`.
pub fn highlight_spans(language: &str, source: &str) -> Vec<HighlightSpan> {
    if !matches!(
        language.trim().to_ascii_lowercase().as_str(),
        "basic" | "tiny_basic"
    ) {
        return Vec::new();
    }
    highlight_basic(source)
}

fn highlight_basic(source: &str) -> Vec<HighlightSpan> {
    let grammar = tiny_basic::parser::compiled_grammar();
    let selectors = basic_selectors();

    // Map byte offsets -> UTF-16 code unit offsets so JS `String.prototype.slice` is exact!
    let mut byte_to_u16 = vec![0usize; source.len() + 1];
    let mut u16_pos = 0usize;
    for (byte_idx, ch) in source.char_indices() {
        byte_to_u16[byte_idx] = u16_pos;
        u16_pos += ch.len_utf16();
    }
    byte_to_u16[source.len()] = u16_pos;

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

        // Other languages return empty for now
        assert!(highlight_spans("forth", "1 2 +").is_empty());
    }
}
