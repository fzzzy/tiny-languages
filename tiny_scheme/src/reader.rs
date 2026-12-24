//! Complete R7RS-small runtime datum reader powering `(read [port])`!
//!
//! Supports:
//! - `#t`/`#true`/`#f`/`#false`, `()`, proper & dotted lists, `#(...)`, `#u8(...)`
//! - `'`, `` ` ``, `,`, `,@` abbreviations
//! - `#\a`, named characters (`#\space`, `#\newline`, `#\alarm`, `#\backspace`,
//!   `#\tab`, `#\return`, `#\delete`, `#\escape`, `#\null`), `#\xNNNN`
//! - Strings with `\a`, `\b`, `\t`, `\n`, `\r`, `\"`, `\\`, `\|`, `\xNNNN;`,
//!   and R7RS intraline whitespace escapes (`\<ws>\n<ws>`)
//! - Pipe-escaped symbols (`|H\x65;llo|`, `|a b|`, `||`, etc.)
//! - `#| nested block comments |#`, `; line comments`, `#; datum comments`
//! - `#!fold-case` / `#!no-fold-case` reader directives
//! - Shared & cyclic datum labels (`#0=(1 . #0#)`, `(#0=(1 2 3) #0#)`)
//! - Hex (`#xNN`), binary (`#b`), octal (`#o`), decimal (`#d`), floats, and integers

use std::collections::HashMap;

/// A datum produced by the R7RS runtime reader (supports shared/cyclic labels).
#[derive(Debug, Clone)]
pub enum ReadDatum {
    Eof,
    Nil,
    Bool(bool),
    Char(char),
    Int(i64),
    Float(f64),
    Num(crate::num::SchemeNum),
    Str(String),
    Symbol(String),
    Pair(Box<ReadDatum>, Box<ReadDatum>),
    Vector(Vec<ReadDatum>),
    Bytevector(Vec<u8>),
    /// `#n=<datum>` definition (allocated into heap so `#n#` can point back to it!)
    LabelDef(u32, Box<ReadDatum>),
    /// `#n#` reference to an earlier `#n=` label
    LabelRef(u32),
}

#[derive(Debug, Clone)]
pub struct ReadError(pub String);

pub struct R7rsReader<'a> {
    src: &'a str,
    pub pos: usize,
    pub fold_case: bool,
    defined_labels: HashMap<u32, bool>,
}

impl<'a> R7rsReader<'a> {
    pub fn new(src: &'a str, pos: usize, fold_case: bool) -> Self {
        Self {
            src,
            pos,
            fold_case,
            defined_labels: HashMap::new(),
        }
    }

    fn rest(&self) -> &'a str {
        &self.src[self.pos..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += ch.len_utf8();
        Some(ch)
    }

    fn is_delimiter(ch: char) -> bool {
        ch.is_whitespace() || matches!(ch, '(' | ')' | '"' | ';' | '|')
    }

    /// Skip whitespace, `;` line comments, nested `#| ... |#` block comments,
    /// `#!fold-case` / `#!no-fold-case` directives, and `#;` datum comments.
    fn skip_atmosphere(&mut self) -> Result<(), ReadError> {
        loop {
            while let Some(ch) = self.peek() {
                if ch.is_whitespace() {
                    self.bump();
                } else {
                    break;
                }
            }
            if self.peek() == Some(';') {
                while let Some(ch) = self.bump() {
                    if ch == '\n' {
                        break;
                    }
                }
                continue;
            }
            if self.rest().starts_with("#|") {
                self.pos += 2;
                let mut depth = 1usize;
                while depth > 0 {
                    if self.rest().starts_with("#|") {
                        self.pos += 2;
                        depth += 1;
                    } else if self.rest().starts_with("|#") {
                        self.pos += 2;
                        depth -= 1;
                    } else if self.bump().is_none() {
                        return Err(ReadError("unterminated #| block comment".into()));
                    }
                }
                continue;
            }
            if self.rest().starts_with("#!fold-case")
                && self.rest()["#!fold-case".len()..]
                    .chars()
                    .next()
                    .is_none_or(Self::is_delimiter)
            {
                self.pos += "#!fold-case".len();
                self.fold_case = true;
                continue;
            }
            if self.rest().starts_with("#!no-fold-case")
                && self.rest()["#!no-fold-case".len()..]
                    .chars()
                    .next()
                    .is_none_or(Self::is_delimiter)
            {
                self.pos += "#!no-fold-case".len();
                self.fold_case = false;
                continue;
            }
            if self.rest().starts_with("#;") {
                self.pos += 2;
                let skipped = self.read_datum()?;
                if matches!(skipped, ReadDatum::Eof) {
                    return Err(ReadError("unexpected EOF after #;".into()));
                }
                continue;
            }
            break;
        }
        Ok(())
    }

    pub fn read_datum(&mut self) -> Result<ReadDatum, ReadError> {
        self.skip_atmosphere()?;
        let Some(ch) = self.peek() else {
            return Ok(ReadDatum::Eof);
        };
        match ch {
            '(' => self.read_list(),
            ')' => Err(ReadError("unexpected ')'".into())),
            '\'' => {
                self.bump();
                let inner = self.read_required_datum("after quote '")?;
                Ok(wrap_tag("quote", inner))
            }
            '`' => {
                self.bump();
                let inner = self.read_required_datum("after quasiquote `")?;
                Ok(wrap_tag("quasiquote", inner))
            }
            ',' => {
                self.bump();
                if self.peek() == Some('@') {
                    self.bump();
                    let inner = self.read_required_datum("after ,@")?;
                    Ok(wrap_tag("unquote-splicing", inner))
                } else {
                    let inner = self.read_required_datum("after ,")?;
                    Ok(wrap_tag("unquote", inner))
                }
            }
            '"' => self.read_string().map(ReadDatum::Str),
            '|' => self.read_pipe_symbol().map(ReadDatum::Symbol),
            '#' => self.read_sharp(),
            _ => self.read_atom(),
        }
    }

    fn read_required_datum(&mut self, ctx: &str) -> Result<ReadDatum, ReadError> {
        let d = self.read_datum()?;
        if matches!(d, ReadDatum::Eof) {
            return Err(ReadError(format!("unexpected EOF {ctx}")));
        }
        Ok(d)
    }

    fn read_list(&mut self) -> Result<ReadDatum, ReadError> {
        self.bump(); // '('
        self.skip_atmosphere()?;
        if self.peek() == Some(')') {
            self.bump();
            return Ok(ReadDatum::Nil);
        }
        let mut elems = Vec::new();
        let tail;
        loop {
            self.skip_atmosphere()?;
            match self.peek() {
                None => return Err(ReadError("unterminated list".into())),
                Some(')') => {
                    self.bump();
                    tail = ReadDatum::Nil;
                    break;
                }
                Some('.')
                    if self.rest()[1..]
                        .chars()
                        .next()
                        .is_none_or(Self::is_delimiter) =>
                {
                    if elems.is_empty() {
                        return Err(ReadError("unexpected '.' at start of list".into()));
                    }
                    self.bump(); // '.'
                    // After `.`, must have exactly one datum then `)` (skipping comments!)
                    self.skip_atmosphere()?;
                    if self.peek() == Some(')') {
                        return Err(ReadError("missing datum after '.'".into()));
                    }
                    let cdr = self.read_required_datum("after '.'")?;
                    self.skip_atmosphere()?;
                    if self.bump() != Some(')') {
                        return Err(ReadError("expected ')' after dotted tail".into()));
                    }
                    tail = cdr;
                    break;
                }
                _ => {
                    let item = self.read_required_datum("in list")?;
                    elems.push(item);
                }
            }
        }
        let mut acc = tail;
        for elem in elems.into_iter().rev() {
            acc = ReadDatum::Pair(Box::new(elem), Box::new(acc));
        }
        Ok(acc)
    }

    fn read_string(&mut self) -> Result<String, ReadError> {
        self.bump(); // opening '"'
        let mut out = String::new();
        loop {
            let Some(ch) = self.bump() else {
                return Err(ReadError("unterminated string".into()));
            };
            if ch == '"' {
                return Ok(out);
            }
            if ch == '\\' {
                let Some(esc) = self.bump() else {
                    return Err(ReadError("unterminated string escape".into()));
                };
                match esc {
                    'a' => out.push('\x07'),
                    'b' => out.push('\x08'),
                    't' => out.push('\t'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '|' => out.push('|'),
                    'x' => {
                        let mut hex = String::new();
                        loop {
                            match self.bump() {
                                Some(';') => break,
                                Some(hc) if hc.is_ascii_hexdigit() => hex.push(hc),
                                _ => return Err(ReadError("invalid \\x escape in string".into())),
                            }
                        }
                        let cp = u32::from_str_radix(&hex, 16)
                            .ok()
                            .and_then(char::from_u32)
                            .ok_or_else(|| ReadError("invalid Unicode scalar in \\x".into()))?;
                        out.push(cp);
                    }
                    ' ' | '\t' | '\n' | '\r' => {
                        // R7RS intraline whitespace escape: `\<intraline-ws>*\n<intraline-ws>*`
                        if esc != '\n' && esc != '\r' {
                            while let Some(c) = self.peek() {
                                if c == ' ' || c == '\t' {
                                    self.bump();
                                } else {
                                    break;
                                }
                            }
                            match self.bump() {
                                Some('\n') => {}
                                Some('\r') => {
                                    if self.peek() == Some('\n') {
                                        self.bump();
                                    }
                                }
                                _ => {
                                    return Err(ReadError(
                                        "expected newline in line continuation".into(),
                                    ));
                                }
                            }
                        } else if esc == '\r' && self.peek() == Some('\n') {
                            self.bump();
                        }
                        while let Some(c) = self.peek() {
                            if c == ' ' || c == '\t' {
                                self.bump();
                            } else {
                                break;
                            }
                        }
                    }
                    other => out.push(other),
                }
            } else {
                out.push(ch);
            }
        }
    }

    fn read_pipe_symbol(&mut self) -> Result<String, ReadError> {
        self.bump(); // opening '|'
        let mut out = String::new();
        loop {
            let Some(ch) = self.bump() else {
                return Err(ReadError("unterminated |symbol|".into()));
            };
            if ch == '|' {
                return Ok(out);
            }
            if ch == '\\' {
                let Some(esc) = self.bump() else {
                    return Err(ReadError("unterminated escape in |symbol|".into()));
                };
                match esc {
                    'a' => out.push('\x07'),
                    'b' => out.push('\x08'),
                    't' => out.push('\t'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    '|' => out.push('|'),
                    '\\' => out.push('\\'),
                    '"' => out.push('"'),
                    'x' => {
                        let mut hex = String::new();
                        loop {
                            match self.bump() {
                                Some(';') => break,
                                Some(hc) if hc.is_ascii_hexdigit() => hex.push(hc),
                                _ => return Err(ReadError("invalid \\x escape in symbol".into())),
                            }
                        }
                        let cp = u32::from_str_radix(&hex, 16)
                            .ok()
                            .and_then(char::from_u32)
                            .ok_or_else(|| ReadError("invalid Unicode scalar in symbol".into()))?;
                        out.push(cp);
                    }
                    other => out.push(other),
                }
            } else {
                out.push(ch);
            }
        }
    }

    fn read_sharp(&mut self) -> Result<ReadDatum, ReadError> {
        self.bump(); // '#'
        let Some(ch) = self.peek() else {
            return Err(ReadError("unexpected EOF after '#'".into()));
        };
        match ch {
            '(' => {
                self.bump();
                let mut elems = Vec::new();
                loop {
                    self.skip_atmosphere()?;
                    match self.peek() {
                        None => return Err(ReadError("unterminated vector".into())),
                        Some(')') => {
                            self.bump();
                            return Ok(ReadDatum::Vector(elems));
                        }
                        _ => elems.push(self.read_required_datum("in vector")?),
                    }
                }
            }
            'u' | 'U' if self.rest().starts_with("u8(") || self.rest().starts_with("U8(") => {
                self.pos += 3;
                let mut bytes = Vec::new();
                loop {
                    self.skip_atmosphere()?;
                    match self.peek() {
                        None => return Err(ReadError("unterminated bytevector".into())),
                        Some(')') => {
                            self.bump();
                            return Ok(ReadDatum::Bytevector(bytes));
                        }
                        _ => match self.read_required_datum("in bytevector")? {
                            ReadDatum::Int(n) if (0..=255).contains(&n) => bytes.push(n as u8),
                            ReadDatum::Num(ref num)
                                if num.to_i64().is_some_and(|n| (0..=255).contains(&n)) =>
                            {
                                bytes.push(num.to_i64().unwrap() as u8)
                            }
                            _ => {
                                return Err(ReadError("bytevector element must be 0..=255".into()));
                            }
                        },
                    }
                }
            }
            '\\' => {
                self.bump();
                let Some(first) = self.bump() else {
                    return Err(ReadError("unexpected EOF after #\\".into()));
                };
                let mut tok = String::new();
                tok.push(first);
                if first.is_ascii_alphabetic() {
                    while let Some(c) = self.peek() {
                        if Self::is_delimiter(c) {
                            break;
                        }
                        tok.push(c);
                        self.bump();
                    }
                }
                let ch = match tok.as_str() {
                    "alarm" => '\x07',
                    "backspace" => '\x08',
                    "delete" => '\x7f',
                    "escape" => '\x1b',
                    "newline" => '\n',
                    "null" => '\0',
                    "return" => '\r',
                    "space" => ' ',
                    "tab" => '\t',
                    other => {
                        if let Some(hex) = other.strip_prefix('x')
                            && !hex.is_empty()
                            && hex.chars().all(|c| c.is_ascii_hexdigit())
                        {
                            u32::from_str_radix(hex, 16)
                                .ok()
                                .and_then(char::from_u32)
                                .ok_or_else(|| ReadError(format!("invalid char #\\{other}")))?
                        } else if other.chars().count() == 1 {
                            first
                        } else {
                            return Err(ReadError(format!("unknown character name #\\{other}")));
                        }
                    }
                };
                Ok(ReadDatum::Char(ch))
            }
            't' | 'T' | 'f' | 'F' => {
                let tok = self.read_token();
                match tok.to_ascii_lowercase().as_str() {
                    "t" | "true" => Ok(ReadDatum::Bool(true)),
                    "f" | "false" => Ok(ReadDatum::Bool(false)),
                    _ => Err(ReadError(format!("invalid # literal #{tok}"))),
                }
            }
            'x' | 'X' | 'b' | 'B' | 'o' | 'O' | 'd' | 'D' | 'e' | 'E' | 'i' | 'I' => {
                let tok = format!("#{}", self.read_token());
                crate::num::parse_number(&tok, 10)
                    .map(ReadDatum::Num)
                    .ok_or_else(|| ReadError(format!("invalid numeric literal '{tok}'")))
            }
            '0'..='9' => {
                let mut digits = String::new();
                while let Some(c) = self.peek() {
                    if c.is_ascii_digit() {
                        digits.push(c);
                        self.bump();
                    } else {
                        break;
                    }
                }
                let id: u32 = digits
                    .parse()
                    .map_err(|_| ReadError("datum label overflow".into()))?;
                match self.bump() {
                    Some('=') => {
                        self.defined_labels.insert(id, true);
                        let inner = self.read_required_datum("after #n=")?;
                        Ok(ReadDatum::LabelDef(id, Box::new(inner)))
                    }
                    Some('#') => {
                        if !self.defined_labels.contains_key(&id) {
                            return Err(ReadError(format!("undefined datum label #{id}#")));
                        }
                        Ok(ReadDatum::LabelRef(id))
                    }
                    _ => Err(ReadError("expected '=' or '#' after datum label".into())),
                }
            }
            other => Err(ReadError(format!("unsupported # syntax '#{other}'"))),
        }
    }

    fn read_token(&mut self) -> String {
        let mut tok = String::new();
        while let Some(ch) = self.peek() {
            if Self::is_delimiter(ch) {
                break;
            }
            tok.push(ch);
            self.bump();
        }
        tok
    }

    fn read_atom(&mut self) -> Result<ReadDatum, ReadError> {
        let tok = self.read_token();
        if tok.is_empty() {
            return Err(ReadError("unexpected empty token".into()));
        }
        if tok == "." {
            return Err(ReadError("unexpected '.'".into()));
        }
        if let Some(num) = crate::num::parse_number(&tok, 10) {
            return Ok(ReadDatum::Num(num));
        }
        let sym = if self.fold_case {
            tok.to_lowercase()
        } else {
            tok
        };
        Ok(ReadDatum::Symbol(sym))
    }
}

fn wrap_tag(tag: &str, inner: ReadDatum) -> ReadDatum {
    ReadDatum::Pair(
        Box::new(ReadDatum::Symbol(tag.into())),
        Box::new(ReadDatum::Pair(Box::new(inner), Box::new(ReadDatum::Nil))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_one(s: &str) -> Result<ReadDatum, ReadError> {
        let mut r = R7rsReader::new(s, 0, false);
        r.read_datum()
    }

    #[test]
    fn reader_escapes_and_error_paths() {
        // String escapes including \\, \r\n line continuation, unknown escape
        assert!(matches!(read_one(r#""a\\b\z""#), Ok(ReadDatum::Str(s)) if s == "a\\bz"));
        assert!(matches!(read_one("\"a\\ \r\n b\""), Ok(ReadDatum::Str(s)) if s == "ab"));
        assert!(matches!(read_one("\"a\\\r\n b\""), Ok(ReadDatum::Str(s)) if s == "ab"));

        // Pipe symbol escapes: \a \b \t \n \r \| \\ \" \x61; \z
        let sym = read_one(r#"|\a\b\t\n\r\|\\\"\x61;\z|"#).unwrap();
        assert!(matches!(sym, ReadDatum::Symbol(s) if s == "\x07\x08\t\n\r|\\\"az"));

        // Character literal delimiter boundary
        assert!(matches!(read_one("(#\\a)"), Ok(ReadDatum::Pair(_, _))));

        // All malformed reader error paths
        let bad = [
            "#| unterminated",
            "#;",
            "'",
            "`",
            ",",
            ",@",
            "(1 2",
            "(1 . 2 3)",
            "\"unterminated\\",
            "\"\\xZZ;\"",
            "\"\\  x\"",
            "|unterminated",
            "|unterminated\\",
            "|\\xZZ;|",
            "#",
            "#(1 2",
            "#u8(1 2",
            "#u8(300)",
            "#u8(abc)",
            "#\\",
            "#\\notacharname",
            "#\\xZZZZ",
            "#trueish",
            "#xZZZ",
            "#0",
            "#999999999999999999999=",
            "#?",
        ];
        for src in bad {
            assert!(read_one(src).is_err(), "expected ReadError for {src:?}");
        }
    }
}
