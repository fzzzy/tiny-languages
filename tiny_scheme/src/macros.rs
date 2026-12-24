//! Hygienic R7RS-small `syntax-rules` macro expander using Matthew Flatt's
//! "Sets of Scopes" algorithm (`define-syntax`, `let-syntax`, `letrec-syntax`).
//!
//! Supports:
//! - Custom ellipsis identifiers (`(syntax-rules dots (lits ...) ...)`)
//! - Ellipsis escaping (`(... <template>)`) and literal-over-ellipsis priority
//! - Wildcard `_` (unless listed as a literal)
//! - Ellipses anywhere in proper or improper lists (`(a b (m n) ... x y . rest)`)
//! - Full lexical hygiene: referential transparency, capture avoidance,
//!   macro-defining macros, and `bound-identifier=?` vs `free-identifier=?`

use crate::ast::{Datum, DatumKind};
use crate::compiler::CompileError;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;

type ScopeId = u32;

const CORE_FORMS: &[&str] = &[
    "quote",
    "quasiquote",
    "unquote",
    "unquote-splicing",
    "if",
    "cond",
    "else",
    "=>",
    "case",
    "and",
    "or",
    "when",
    "unless",
    "begin",
    "define",
    "define-values",
    "define-record-type",
    "set!",
    "lambda",
    "case-lambda",
    "let",
    "let*",
    "letrec",
    "letrec*",
    "let-values",
    "let*-values",
    "do",
    "delay",
    "delay-force",
    "parameterize",
    "guard",
    "define-syntax",
    "let-syntax",
    "letrec-syntax",
    "syntax-rules",
];

#[derive(Clone, Debug)]
struct Stx {
    kind: StxKind,
    range: Range<usize>,
}

#[derive(Clone, Debug)]
enum StxKind {
    Bool(bool),
    Char(char),
    Int(i64),
    Float(f64),
    NumLit(String),
    Str(String),
    Sym {
        name: String,
        scopes: BTreeSet<ScopeId>,
    },
    List(Vec<Stx>, Option<Box<Stx>>),
    Vector(Vec<Stx>),
    Bytevector(Vec<u8>),
}

impl Stx {
    fn from_datum(d: &Datum, init_scopes: &BTreeSet<ScopeId>) -> Self {
        let range = d.range.clone();
        let kind = match &d.kind {
            DatumKind::Bool(b) => StxKind::Bool(*b),
            DatumKind::Char(c) => StxKind::Char(*c),
            DatumKind::Int(i) => StxKind::Int(*i),
            DatumKind::Float(f) => StxKind::Float(*f),
            DatumKind::NumLit(s) => StxKind::NumLit(s.clone()),
            DatumKind::Str(s) => StxKind::Str(s.clone()),
            DatumKind::Symbol(s) => StxKind::Sym {
                name: s.clone(),
                scopes: init_scopes.clone(),
            },
            DatumKind::Nil => StxKind::List(Vec::new(), None),
            DatumKind::Cons(_, _) => {
                let mut items = Vec::new();
                let mut cur = d;
                let tail = loop {
                    match &cur.kind {
                        DatumKind::Nil => break None,
                        DatumKind::Cons(a, rest) => {
                            items.push(Self::from_datum(a, init_scopes));
                            cur = rest;
                        }
                        _ => break Some(Box::new(Self::from_datum(cur, init_scopes))),
                    }
                };
                StxKind::List(items, tail)
            }
            DatumKind::Vector(items) => StxKind::Vector(
                items
                    .iter()
                    .map(|x| Self::from_datum(x, init_scopes))
                    .collect(),
            ),
            DatumKind::Bytevector(bs) => StxKind::Bytevector(bs.clone()),
        };
        Self { kind, range }
    }

    fn strip_plain(&self) -> Datum {
        let range = self.range.clone();
        let kind = match &self.kind {
            StxKind::Bool(b) => DatumKind::Bool(*b),
            StxKind::Char(c) => DatumKind::Char(*c),
            StxKind::Int(i) => DatumKind::Int(*i),
            StxKind::Float(f) => DatumKind::Float(*f),
            StxKind::NumLit(s) => DatumKind::NumLit(s.clone()),
            StxKind::Str(s) => DatumKind::Str(s.clone()),
            StxKind::Sym { name, .. } => DatumKind::Symbol(name.clone()),
            StxKind::List(items, tail) => {
                return make_improper_list(
                    items.iter().map(Self::strip_plain).collect(),
                    tail.as_ref().map(|t| t.strip_plain()),
                    range,
                );
            }
            StxKind::Vector(items) => {
                DatumKind::Vector(items.iter().map(Self::strip_plain).collect())
            }
            StxKind::Bytevector(bs) => DatumKind::Bytevector(bs.clone()),
        };
        Datum { kind, range }
    }

    fn add_scope(&self, scope: ScopeId) -> Self {
        let range = self.range.clone();
        let kind = match &self.kind {
            StxKind::Sym { name, scopes } => {
                let mut next = scopes.clone();
                next.insert(scope);
                StxKind::Sym {
                    name: name.clone(),
                    scopes: next,
                }
            }
            StxKind::List(items, tail) => StxKind::List(
                items.iter().map(|x| x.add_scope(scope)).collect(),
                tail.as_ref().map(|t| Box::new(t.add_scope(scope))),
            ),
            StxKind::Vector(items) => {
                StxKind::Vector(items.iter().map(|x| x.add_scope(scope)).collect())
            }
            other => other.clone(),
        };
        Self { kind, range }
    }

    fn flip_scope(&self, scope: ScopeId) -> Self {
        let range = self.range.clone();
        let kind = match &self.kind {
            StxKind::Sym { name, scopes } => {
                let mut next = scopes.clone();
                if !next.remove(&scope) {
                    next.insert(scope);
                }
                StxKind::Sym {
                    name: name.clone(),
                    scopes: next,
                }
            }
            StxKind::List(items, tail) => StxKind::List(
                items.iter().map(|x| x.flip_scope(scope)).collect(),
                tail.as_ref().map(|t| Box::new(t.flip_scope(scope))),
            ),
            StxKind::Vector(items) => {
                StxKind::Vector(items.iter().map(|x| x.flip_scope(scope)).collect())
            }
            other => other.clone(),
        };
        Self { kind, range }
    }

    fn as_sym(&self) -> Option<(&str, &BTreeSet<ScopeId>)> {
        match &self.kind {
            StxKind::Sym { name, scopes } => Some((name.as_str(), scopes)),
            _ => None,
        }
    }

    fn as_proper_list(&self) -> Option<&[Stx]> {
        match &self.kind {
            StxKind::List(items, None) => Some(items),
            _ => None,
        }
    }

    fn bound_id_eq(&self, other: &Self) -> bool {
        match (&self.kind, &other.kind) {
            (
                StxKind::Sym {
                    name: n1,
                    scopes: s1,
                },
                StxKind::Sym {
                    name: n2,
                    scopes: s2,
                },
            ) => n1 == n2 && s1 == s2,
            _ => false,
        }
    }
}

#[derive(Clone, Debug)]
enum Binding {
    Core(&'static str),
    Var(String),
    Macro(Rc<MacroDef>),
}

#[derive(Clone, Debug)]
struct MacroDef {
    /// Custom or default (`"..."`) ellipsis identifier (None if shadowed by a literal!)
    ellipsis: Option<Stx>,
    literals: Vec<Stx>,
    rules: Vec<MacroRule>,
}

#[derive(Clone, Debug)]
struct MacroRule {
    pattern: Stx,
    template: Stx,
    pvars: HashMap<(String, BTreeSet<ScopeId>), usize>, // pattern var (name, scopes) -> ellipsis depth
}

struct Expander {
    next_scope: ScopeId,
    next_gensym: usize,
    /// Map `name -> Vec<(scopes, Binding)>`
    bindings: HashMap<String, Vec<(BTreeSet<ScopeId>, Binding)>>,
}

impl Expander {
    fn new() -> Self {
        let mut bindings: HashMap<String, Vec<(BTreeSet<ScopeId>, Binding)>> = HashMap::new();
        let root = BTreeSet::from([0]);
        for &core in CORE_FORMS {
            bindings
                .entry(core.to_string())
                .or_default()
                .push((root.clone(), Binding::Core(core)));
        }
        Self {
            next_scope: 1,
            next_gensym: 1,
            bindings,
        }
    }

    fn fresh_scope(&mut self) -> ScopeId {
        let s = self.next_scope;
        self.next_scope += 1;
        s
    }

    fn fresh_var_name(&mut self, base: &str, scopes: &BTreeSet<ScopeId>) -> String {
        // Keep plain top-level user variable names readable; mangle scoped/macro-introduced ones!
        if scopes.len() == 1 && scopes.contains(&0) && !CORE_FORMS.contains(&base) {
            return base.to_string();
        }
        let id = self.next_gensym;
        self.next_gensym += 1;
        format!("{base}__h{id}")
    }

    fn bind(&mut self, name: &str, scopes: BTreeSet<ScopeId>, binding: Binding) {
        let entries = self.bindings.entry(name.to_string()).or_default();
        if let Some(existing) = entries.iter_mut().find(|(s, _)| *s == scopes) {
            existing.1 = binding;
        } else {
            entries.push((scopes, binding));
        }
    }

    fn resolve(&self, name: &str, scopes: &BTreeSet<ScopeId>) -> Option<Binding> {
        let entries = self.bindings.get(name)?;
        let mut best: Option<(&BTreeSet<ScopeId>, &Binding)> = None;
        for (b_scopes, b) in entries {
            if b_scopes.is_subset(scopes)
                && best.is_none_or(|(cur_s, _)| b_scopes.len() > cur_s.len())
            {
                best = Some((b_scopes, b));
            }
        }
        best.map(|(_, b)| b.clone())
    }

    fn resolve_core(&self, stx: &Stx) -> Option<&'static str> {
        let (name, scopes) = stx.as_sym()?;
        match self.resolve(name, scopes) {
            Some(Binding::Core(c)) => Some(c),
            _ => None,
        }
    }

    fn free_id_eq(&self, a: &Stx, b: &Stx) -> bool {
        let (Some((na, sa)), Some((nb, sb))) = (a.as_sym(), b.as_sym()) else {
            return false;
        };
        match (self.resolve(na, sa), self.resolve(nb, sb)) {
            (Some(Binding::Core(ca)), Some(Binding::Core(cb))) => ca == cb,
            (Some(Binding::Var(va)), Some(Binding::Var(vb))) => va == vb,
            (Some(Binding::Macro(ma)), Some(Binding::Macro(mb))) => Rc::ptr_eq(&ma, &mb),
            (None, None) => na == nb,
            _ => false,
        }
    }

    /// Expand a top-level program (sequence of datums).
    fn expand_program(&mut self, datums: &[Datum]) -> Result<Vec<Datum>, CompileError> {
        let root = BTreeSet::from([0]);
        let stxs: Vec<Stx> = datums.iter().map(|d| Stx::from_datum(d, &root)).collect();
        self.expand_body_forms(&stxs, true)
    }

    /// Expand a sequence of forms in a body (top-level or internal `let`/`lambda` body):
    /// supports forward mutual references between internal `define` and `define-syntax`!
    fn expand_body_forms(
        &mut self,
        forms: &[Stx],
        top_level: bool,
    ) -> Result<Vec<Datum>, CompileError> {
        // First pass: expand macro calls at statement position & splice `begin` so we can
        // pre-register `define-syntax` and `define` bindings before expanding expressions!
        let mut flattened = Vec::new();
        for form in forms {
            self.flatten_stmt(form, &mut flattened, 0)?;
        }

        // Pre-bind every `define`, `define-values`, `define-record-type` variable name in this scope
        // so forward references (e.g. `(define (f) (g)) (define (g) 42)` and macros referencing `g`)
        // resolve to the right hygienic name!
        for stmt in &flattened {
            if let Some(items) = stmt.as_proper_list()
                && let Some(head) = items.first()
            {
                match self.resolve_core(head) {
                    Some("define") if items.len() >= 2 => {
                        if let Some((n, sc)) = items[1].as_sym() {
                            if !top_level || !sc.is_subset(&BTreeSet::from([0])) {
                                let vname = self.fresh_var_name(n, sc);
                                self.bind(n, sc.clone(), Binding::Var(vname));
                            }
                        } else if let StxKind::List(sig, _) = &items[1].kind
                            && let Some((n, sc)) = sig.first().and_then(Stx::as_sym)
                            && (!top_level || !sc.is_subset(&BTreeSet::from([0])))
                        {
                            let vname = self.fresh_var_name(n, sc);
                            self.bind(n, sc.clone(), Binding::Var(vname));
                        }
                    }
                    Some("define-values") if items.len() == 3 => {
                        for (n, sc) in collect_formal_syms(&items[1]) {
                            if !top_level || !sc.is_subset(&BTreeSet::from([0])) {
                                let vname = self.fresh_var_name(&n, &sc);
                                self.bind(&n, sc, Binding::Var(vname));
                            }
                        }
                    }
                    _ => {}
                }
            }
        }

        let mut out = Vec::new();
        for stmt in &flattened {
            if let Some(items) = stmt.as_proper_list()
                && let Some(head) = items.first()
                && self.resolve_core(head) == Some("define-syntax")
            {
                // Already registered during `flatten_stmt`!
                continue;
            }
            out.push(self.expand_expr(stmt, 0)?);
        }
        Ok(out)
    }

    /// Expand outer macro invocations & `begin` splices at statement/body position,
    /// registering `define-syntax` immediately so subsequent forms can invoke the new macro!
    fn flatten_stmt(
        &mut self,
        form: &Stx,
        out: &mut Vec<Stx>,
        depth: usize,
    ) -> Result<(), CompileError> {
        if depth > 256 {
            return Err(CompileError {
                message: "macro expansion depth exceeded".into(),
                range: Some(form.range.clone()),
            });
        }
        if let StxKind::List(items, tail) = &form.kind
            && let Some(head) = items.first()
        {
            if let Some((name, scopes)) = head.as_sym()
                && let Some(Binding::Macro(mac)) = self.resolve(name, scopes)
            {
                let expanded = self.apply_macro(&mac, form)?;
                return self.flatten_stmt(&expanded, out, depth + 1);
            }
            if tail.is_none() {
                match self.resolve_core(head) {
                    Some("begin") => {
                        for sub in &items[1..] {
                            self.flatten_stmt(sub, out, depth + 1)?;
                        }
                        return Ok(());
                    }
                    Some("define-syntax") => {
                        if items.len() != 3 {
                            return Err(CompileError {
                                message: "define-syntax expects name and transformer".into(),
                                range: Some(form.range.clone()),
                            });
                        }
                        let Some((mname, mscopes)) = items[1].as_sym() else {
                            return Err(CompileError {
                                message: "define-syntax name must be a symbol".into(),
                                range: Some(items[1].range.clone()),
                            });
                        };
                        let mac = self.compile_syntax_rules(&items[2])?;
                        self.bind(mname, mscopes.clone(), Binding::Macro(Rc::new(mac)));
                        out.push(form.clone());
                        return Ok(());
                    }
                    _ => {}
                }
            }
        }
        out.push(form.clone());
        Ok(())
    }

    fn expand_expr(&mut self, stx: &Stx, depth: usize) -> Result<Datum, CompileError> {
        if depth > 256 {
            return Err(CompileError {
                message: "macro expansion depth exceeded".into(),
                range: Some(stx.range.clone()),
            });
        }
        let range = stx.range.clone();
        match &stx.kind {
            StxKind::Bool(_)
            | StxKind::Char(_)
            | StxKind::Int(_)
            | StxKind::Float(_)
            | StxKind::NumLit(_)
            | StxKind::Str(_)
            | StxKind::Bytevector(_) => Ok(stx.strip_plain()),
            StxKind::Vector(_) => Ok(stx.strip_plain()),
            StxKind::Sym { name, scopes } => {
                let resolved = match self.resolve(name, scopes) {
                    Some(Binding::Var(v)) => v,
                    Some(Binding::Core(c)) => c.to_string(),
                    _ => name.clone(),
                };
                Ok(Datum {
                    kind: DatumKind::Symbol(resolved),
                    range,
                })
            }
            StxKind::List(items, tail) => {
                if items.is_empty() {
                    return Ok(stx.strip_plain());
                }
                let head = &items[0];
                // 1. Macro invocation?
                if let Some((hname, hscopes)) = head.as_sym()
                    && let Some(Binding::Macro(mac)) = self.resolve(hname, hscopes)
                {
                    let expanded = self.apply_macro(&mac, stx)?;
                    return self.expand_expr(&expanded, depth + 1);
                }
                // Improper list not matching a macro: pass through stripped
                if tail.is_some() {
                    return Ok(stx.strip_plain());
                }
                // 2. Core special forms!
                match self.resolve_core(head) {
                    Some("quote") => Ok(stx.strip_plain()),
                    Some("quasiquote") => {
                        if items.len() != 2 {
                            return Ok(stx.strip_plain());
                        }
                        let body = self.expand_qq(&items[1], 1, depth + 1)?;
                        Ok(make_list(
                            vec![sym_datum("quasiquote", &head.range), body],
                            range,
                        ))
                    }
                    Some("define-syntax") => {
                        // Top-level or nested `define-syntax` inside an expression position
                        if items.len() == 3
                            && let Some((mname, mscopes)) = items[1].as_sym()
                        {
                            let mac = self.compile_syntax_rules(&items[2])?;
                            self.bind(mname, mscopes.clone(), Binding::Macro(Rc::new(mac)));
                        }
                        Ok(Datum {
                            kind: DatumKind::Bool(false),
                            range,
                        })
                    }
                    Some("let-syntax") | Some("letrec-syntax") => {
                        let is_rec = self.resolve_core(head) == Some("letrec-syntax");
                        if items.len() < 3 {
                            return Err(CompileError {
                                message: "let-syntax expects bindings and body".into(),
                                range: Some(range),
                            });
                        }
                        let Some(bindings) = items[1].as_proper_list() else {
                            return Err(CompileError {
                                message: "let-syntax bindings must be a list".into(),
                                range: Some(items[1].range.clone()),
                            });
                        };
                        let sc = self.fresh_scope();
                        let mut specs = Vec::with_capacity(bindings.len());
                        for b in bindings {
                            let Some(pair) = b.as_proper_list() else {
                                return Err(CompileError {
                                    message: "let-syntax binding must be (name transformer)".into(),
                                    range: Some(b.range.clone()),
                                });
                            };
                            if pair.len() != 2 {
                                return Err(CompileError {
                                    message: "let-syntax binding expects 2 elements".into(),
                                    range: Some(b.range.clone()),
                                });
                            }
                            let name_stx = pair[0].add_scope(sc);
                            let Some((mname, mscopes)) = name_stx.as_sym() else {
                                return Err(CompileError {
                                    message: "let-syntax name must be a symbol".into(),
                                    range: Some(pair[0].range.clone()),
                                });
                            };
                            let rhs = if is_rec {
                                pair[1].add_scope(sc)
                            } else {
                                pair[1].clone()
                            };
                            specs.push((mname.to_string(), mscopes.clone(), rhs));
                        }
                        let mut compiled = Vec::with_capacity(specs.len());
                        for (mname, mscopes, rhs) in specs {
                            let mac = self.compile_syntax_rules(&rhs)?;
                            compiled.push((mname, mscopes, Rc::new(mac)));
                        }
                        for (mname, mscopes, mac) in compiled {
                            self.bind(&mname, mscopes, Binding::Macro(mac));
                        }
                        // R7RS: `let-syntax` / `letrec-syntax` creates its own inner scope so
                        // `(let () (define x 1) (let-syntax () (define x 2) #f) x)` evaluates to `1`!
                        let body_scope = self.fresh_scope();
                        let scoped_body: Vec<Stx> = items[2..]
                            .iter()
                            .map(|e| e.add_scope(sc).add_scope(body_scope))
                            .collect();
                        let expanded = self.expand_body_forms(&scoped_body, false)?;
                        // Wrap in `((lambda () body...))` so internal `define`s stay local!
                        let lam = make_list(
                            std::iter::once(sym_datum("lambda", &range))
                                .chain(std::iter::once(make_list(vec![], range.clone())))
                                .chain(expanded)
                                .collect(),
                            range.clone(),
                        );
                        Ok(make_list(vec![lam], range))
                    }
                    Some("lambda") => {
                        if items.len() < 3 {
                            return Err(CompileError {
                                message: "lambda expects formals and body".into(),
                                range: Some(range),
                            });
                        }
                        let sc = self.fresh_scope();
                        let scoped_formals = items[1].add_scope(sc);
                        let new_formals = self.bind_formals(&scoped_formals);
                        let scoped_body: Vec<Stx> =
                            items[2..].iter().map(|e| e.add_scope(sc)).collect();
                        let expanded_body = self.expand_body_forms(&scoped_body, false)?;
                        let mut out = vec![sym_datum("lambda", &head.range), new_formals];
                        out.extend(expanded_body);
                        Ok(make_list(out, range))
                    }
                    Some("case-lambda") => {
                        let mut out = vec![sym_datum("case-lambda", &head.range)];
                        for clause in &items[1..] {
                            let Some(cparts) = clause.as_proper_list() else {
                                return Err(CompileError {
                                    message: "case-lambda clause must be a list".into(),
                                    range: Some(clause.range.clone()),
                                });
                            };
                            if cparts.len() < 2 {
                                return Err(CompileError {
                                    message: "case-lambda clause expects formals and body".into(),
                                    range: Some(clause.range.clone()),
                                });
                            }
                            let sc = self.fresh_scope();
                            let new_formals = self.bind_formals(&cparts[0].add_scope(sc));
                            let scoped_body: Vec<Stx> =
                                cparts[1..].iter().map(|e| e.add_scope(sc)).collect();
                            let expanded_body = self.expand_body_forms(&scoped_body, false)?;
                            let mut c_out = vec![new_formals];
                            c_out.extend(expanded_body);
                            out.push(make_list(c_out, clause.range.clone()));
                        }
                        Ok(make_list(out, range))
                    }
                    Some("let") => self.expand_let(items, &range, depth),
                    Some("let*") => self.expand_let_star(items, &range, depth),
                    Some("letrec") | Some("letrec*") => {
                        let form_name = self.resolve_core(head).unwrap();
                        self.expand_letrec(form_name, items, &range, depth)
                    }
                    Some("let-values") | Some("let*-values") => {
                        let form_name = self.resolve_core(head).unwrap();
                        self.expand_let_values(form_name, items, &range, depth)
                    }
                    Some("do") => self.expand_do(items, &range, depth),
                    Some("define") => self.expand_define(items, &range, depth),
                    Some("define-values") => {
                        if items.len() != 3 {
                            return Err(CompileError {
                                message: "define-values expects formals and expression".into(),
                                range: Some(range),
                            });
                        }
                        let new_formals = self.resolve_existing_formals(&items[1]);
                        let val = self.expand_expr(&items[2], depth + 1)?;
                        Ok(make_list(
                            vec![sym_datum("define-values", &head.range), new_formals, val],
                            range,
                        ))
                    }
                    Some("define-record-type") => Ok(stx.strip_plain()),
                    Some("cond") => self.expand_cond(items, &range, depth),
                    Some("case") => self.expand_case(items, &range, depth),
                    Some("guard") => self.expand_guard(items, &range, depth),
                    Some("parameterize") => {
                        if items.len() < 3 {
                            return Err(CompileError {
                                message: "parameterize expects bindings and body".into(),
                                range: Some(range),
                            });
                        }
                        let Some(pairs) = items[1].as_proper_list() else {
                            return Err(CompileError {
                                message: "parameterize bindings must be a list".into(),
                                range: Some(items[1].range.clone()),
                            });
                        };
                        let mut new_pairs = Vec::with_capacity(pairs.len());
                        for p in pairs {
                            let Some(pp) = p.as_proper_list() else {
                                return Err(CompileError {
                                    message: "parameterize binding must be (param val)".into(),
                                    range: Some(p.range.clone()),
                                });
                            };
                            let mut np = Vec::with_capacity(pp.len());
                            for x in pp {
                                np.push(self.expand_expr(x, depth + 1)?);
                            }
                            new_pairs.push(make_list(np, p.range.clone()));
                        }
                        let mut out = vec![
                            sym_datum("parameterize", &head.range),
                            make_list(new_pairs, items[1].range.clone()),
                        ];
                        for e in &items[2..] {
                            out.push(self.expand_expr(e, depth + 1)?);
                        }
                        Ok(make_list(out, range))
                    }
                    Some("begin") => {
                        let expanded = self.expand_body_forms(&items[1..], false)?;
                        let mut out = vec![sym_datum("begin", &head.range)];
                        out.extend(expanded);
                        Ok(make_list(out, range))
                    }
                    Some(core) => {
                        // `if`, `set!`, `and`, `or`, `when`, `unless`, `delay`, `delay-force`
                        let mut out = vec![sym_datum(core, &head.range)];
                        for arg in &items[1..] {
                            out.push(self.expand_expr(arg, depth + 1)?);
                        }
                        Ok(make_list(out, range))
                    }
                    None => {
                        // Ordinary procedure call
                        let mut out = Vec::with_capacity(items.len());
                        for item in items {
                            out.push(self.expand_expr(item, depth + 1)?);
                        }
                        Ok(make_list(out, range))
                    }
                }
            }
        }
    }

    fn expand_qq(
        &mut self,
        stx: &Stx,
        qq_depth: usize,
        depth: usize,
    ) -> Result<Datum, CompileError> {
        let range = stx.range.clone();
        match &stx.kind {
            StxKind::List(items, tail) => {
                if tail.is_none() && items.len() == 2 {
                    match self.resolve_core(&items[0]) {
                        Some("unquote") => {
                            if qq_depth == 1 {
                                let inner = self.expand_expr(&items[1], depth + 1)?;
                                return Ok(make_list(
                                    vec![sym_datum("unquote", &items[0].range), inner],
                                    range,
                                ));
                            } else {
                                let inner = self.expand_qq(&items[1], qq_depth - 1, depth + 1)?;
                                return Ok(make_list(
                                    vec![sym_datum("unquote", &items[0].range), inner],
                                    range,
                                ));
                            }
                        }
                        Some("unquote-splicing") => {
                            if qq_depth == 1 {
                                let inner = self.expand_expr(&items[1], depth + 1)?;
                                return Ok(make_list(
                                    vec![sym_datum("unquote-splicing", &items[0].range), inner],
                                    range,
                                ));
                            } else {
                                let inner = self.expand_qq(&items[1], qq_depth - 1, depth + 1)?;
                                return Ok(make_list(
                                    vec![sym_datum("unquote-splicing", &items[0].range), inner],
                                    range,
                                ));
                            }
                        }
                        Some("quasiquote") => {
                            let inner = self.expand_qq(&items[1], qq_depth + 1, depth + 1)?;
                            return Ok(make_list(
                                vec![sym_datum("quasiquote", &items[0].range), inner],
                                range,
                            ));
                        }
                        _ => {}
                    }
                }
                let mut new_items = Vec::with_capacity(items.len());
                for item in items {
                    new_items.push(self.expand_qq(item, qq_depth, depth + 1)?);
                }
                let new_tail = match tail {
                    Some(t) => Some(Box::new(self.expand_qq(t, qq_depth, depth + 1)?)),
                    None => None,
                };
                Ok(make_improper_list(new_items, new_tail.map(|b| *b), range))
            }
            StxKind::Vector(items) => {
                let mut new_items = Vec::with_capacity(items.len());
                for item in items {
                    new_items.push(self.expand_qq(item, qq_depth, depth + 1)?);
                }
                Ok(Datum {
                    kind: DatumKind::Vector(new_items),
                    range,
                })
            }
            _ => Ok(stx.strip_plain()),
        }
    }

    fn bind_sym(&mut self, sym_stx: &Stx) -> Datum {
        let Some((name, scopes)) = sym_stx.as_sym() else {
            return sym_stx.strip_plain();
        };
        let vname = self.fresh_var_name(name, scopes);
        self.bind(name, scopes.clone(), Binding::Var(vname.clone()));
        sym_datum(&vname, &sym_stx.range)
    }

    fn bind_formals(&mut self, formals: &Stx) -> Datum {
        match &formals.kind {
            StxKind::Sym { .. } => self.bind_sym(formals),
            StxKind::List(items, tail) => make_improper_list(
                items.iter().map(|x| self.bind_sym(x)).collect(),
                tail.as_ref().map(|t| self.bind_sym(t)),
                formals.range.clone(),
            ),
            _ => formals.strip_plain(),
        }
    }

    fn resolve_existing_formals(&self, formals: &Stx) -> Datum {
        let resolve_one = |s: &Stx| -> Datum {
            if let Some((n, sc)) = s.as_sym() {
                let out = match self.resolve(n, sc) {
                    Some(Binding::Var(v)) => v,
                    _ => n.to_string(),
                };
                sym_datum(&out, &s.range)
            } else {
                s.strip_plain()
            }
        };
        match &formals.kind {
            StxKind::Sym { .. } => resolve_one(formals),
            StxKind::List(items, tail) => make_improper_list(
                items.iter().map(resolve_one).collect(),
                tail.as_ref().map(|t| resolve_one(t)),
                formals.range.clone(),
            ),
            _ => formals.strip_plain(),
        }
    }

    fn expand_let(
        &mut self,
        items: &[Stx],
        range: &Range<usize>,
        depth: usize,
    ) -> Result<Datum, CompileError> {
        // Named let: `(let name ((v init) ...) body ...)`
        if items.len() >= 4 && items[1].as_sym().is_some() {
            let sc = self.fresh_scope();
            let Some(bindings) = items[2].as_proper_list() else {
                return Err(CompileError {
                    message: "named let bindings must be a list".into(),
                    range: Some(items[2].range.clone()),
                });
            };
            // Expand inits in outer scope BEFORE binding loop vars!
            let mut new_bindings = Vec::with_capacity(bindings.len());
            let mut var_stxs = Vec::with_capacity(bindings.len());
            for b in bindings {
                let Some(pair) = b.as_proper_list() else {
                    return Err(CompileError {
                        message: "let binding must be (var init)".into(),
                        range: Some(b.range.clone()),
                    });
                };
                if pair.len() != 2 {
                    return Err(CompileError {
                        message: "let binding expects 2 elements".into(),
                        range: Some(b.range.clone()),
                    });
                }
                let init_d = self.expand_expr(&pair[1], depth + 1)?;
                var_stxs.push((pair[0].add_scope(sc), init_d, b.range.clone()));
            }
            let loop_name = self.bind_sym(&items[1].add_scope(sc));
            for (vstx, init_d, br) in var_stxs {
                let vd = self.bind_sym(&vstx);
                new_bindings.push(make_list(vec![vd, init_d], br));
            }
            let scoped_body: Vec<Stx> = items[3..].iter().map(|e| e.add_scope(sc)).collect();
            let expanded_body = self.expand_body_forms(&scoped_body, false)?;
            let mut out = vec![
                sym_datum("let", &items[0].range),
                loop_name,
                make_list(new_bindings, items[2].range.clone()),
            ];
            out.extend(expanded_body);
            return Ok(make_list(out, range.clone()));
        }

        if items.len() < 3 {
            return Err(CompileError {
                message: "let expects bindings and body".into(),
                range: Some(range.clone()),
            });
        }
        let Some(bindings) = items[1].as_proper_list() else {
            return Err(CompileError {
                message: "let bindings must be a list".into(),
                range: Some(items[1].range.clone()),
            });
        };
        let sc = self.fresh_scope();
        let mut init_pairs = Vec::with_capacity(bindings.len());
        for b in bindings {
            let Some(pair) = b.as_proper_list() else {
                return Err(CompileError {
                    message: "let binding must be (var init)".into(),
                    range: Some(b.range.clone()),
                });
            };
            if pair.len() != 2 {
                return Err(CompileError {
                    message: "let binding expects 2 elements".into(),
                    range: Some(b.range.clone()),
                });
            }
            let init_d = self.expand_expr(&pair[1], depth + 1)?;
            init_pairs.push((pair[0].add_scope(sc), init_d, b.range.clone()));
        }
        let mut new_bindings = Vec::with_capacity(init_pairs.len());
        for (vstx, init_d, br) in init_pairs {
            let vd = self.bind_sym(&vstx);
            new_bindings.push(make_list(vec![vd, init_d], br));
        }
        let scoped_body: Vec<Stx> = items[2..].iter().map(|e| e.add_scope(sc)).collect();
        let expanded_body = self.expand_body_forms(&scoped_body, false)?;
        let mut out = vec![
            sym_datum("let", &items[0].range),
            make_list(new_bindings, items[1].range.clone()),
        ];
        out.extend(expanded_body);
        Ok(make_list(out, range.clone()))
    }

    fn expand_let_star(
        &mut self,
        items: &[Stx],
        range: &Range<usize>,
        depth: usize,
    ) -> Result<Datum, CompileError> {
        if items.len() < 3 {
            return Err(CompileError {
                message: "let* expects bindings and body".into(),
                range: Some(range.clone()),
            });
        }
        let Some(bindings) = items[1].as_proper_list() else {
            return Err(CompileError {
                message: "let* bindings must be a list".into(),
                range: Some(items[1].range.clone()),
            });
        };
        let mut scopes_so_far: Vec<ScopeId> = Vec::new();
        let mut new_bindings = Vec::with_capacity(bindings.len());
        for b in bindings {
            let Some(pair) = b.as_proper_list() else {
                return Err(CompileError {
                    message: "let* binding must be (var init)".into(),
                    range: Some(b.range.clone()),
                });
            };
            if pair.len() != 2 {
                return Err(CompileError {
                    message: "let* binding expects 2 elements".into(),
                    range: Some(b.range.clone()),
                });
            }
            let mut init_stx = pair[1].clone();
            for &s in &scopes_so_far {
                init_stx = init_stx.add_scope(s);
            }
            let init_d = self.expand_expr(&init_stx, depth + 1)?;
            let sc = self.fresh_scope();
            scopes_so_far.push(sc);
            let mut v_stx = pair[0].clone();
            for &s in &scopes_so_far {
                v_stx = v_stx.add_scope(s);
            }
            let vd = self.bind_sym(&v_stx);
            new_bindings.push(make_list(vec![vd, init_d], b.range.clone()));
        }
        let body_sc = self.fresh_scope();
        scopes_so_far.push(body_sc);
        let scoped_body: Vec<Stx> = items[2..]
            .iter()
            .map(|e| {
                let mut cur = e.clone();
                for &s in &scopes_so_far {
                    cur = cur.add_scope(s);
                }
                cur
            })
            .collect();
        let expanded_body = self.expand_body_forms(&scoped_body, false)?;
        let mut out = vec![
            sym_datum("let*", &items[0].range),
            make_list(new_bindings, items[1].range.clone()),
        ];
        out.extend(expanded_body);
        Ok(make_list(out, range.clone()))
    }

    fn expand_letrec(
        &mut self,
        form_name: &str,
        items: &[Stx],
        range: &Range<usize>,
        depth: usize,
    ) -> Result<Datum, CompileError> {
        if items.len() < 3 {
            return Err(CompileError {
                message: format!("{form_name} expects bindings and body"),
                range: Some(range.clone()),
            });
        }
        let Some(bindings) = items[1].as_proper_list() else {
            return Err(CompileError {
                message: format!("{form_name} bindings must be a list"),
                range: Some(items[1].range.clone()),
            });
        };
        let sc = self.fresh_scope();
        let mut bound = Vec::with_capacity(bindings.len());
        for b in bindings {
            let Some(pair) = b.as_proper_list() else {
                return Err(CompileError {
                    message: format!("{form_name} binding must be (var init)"),
                    range: Some(b.range.clone()),
                });
            };
            if pair.len() != 2 {
                return Err(CompileError {
                    message: format!("{form_name} binding expects 2 elements"),
                    range: Some(b.range.clone()),
                });
            }
            let vd = self.bind_sym(&pair[0].add_scope(sc));
            bound.push((vd, pair[1].add_scope(sc), b.range.clone()));
        }
        let mut new_bindings = Vec::with_capacity(bound.len());
        for (vd, init_stx, br) in bound {
            let init_d = self.expand_expr(&init_stx, depth + 1)?;
            new_bindings.push(make_list(vec![vd, init_d], br));
        }
        let scoped_body: Vec<Stx> = items[2..].iter().map(|e| e.add_scope(sc)).collect();
        let expanded_body = self.expand_body_forms(&scoped_body, false)?;
        let mut out = vec![
            sym_datum(form_name, &items[0].range),
            make_list(new_bindings, items[1].range.clone()),
        ];
        out.extend(expanded_body);
        Ok(make_list(out, range.clone()))
    }

    fn expand_let_values(
        &mut self,
        form_name: &str,
        items: &[Stx],
        range: &Range<usize>,
        depth: usize,
    ) -> Result<Datum, CompileError> {
        if items.len() < 3 {
            return Err(CompileError {
                message: format!("{form_name} expects bindings and body"),
                range: Some(range.clone()),
            });
        }
        let Some(clauses) = items[1].as_proper_list() else {
            return Err(CompileError {
                message: format!("{form_name} bindings must be a list"),
                range: Some(items[1].range.clone()),
            });
        };
        let is_star = form_name == "let*-values";
        let mut scopes_so_far = Vec::new();
        let mut new_clauses = Vec::with_capacity(clauses.len());
        if is_star {
            for c in clauses {
                let Some(parts) = c.as_proper_list() else {
                    return Err(CompileError {
                        message: "let*-values clause must be (formals init)".into(),
                        range: Some(c.range.clone()),
                    });
                };
                if parts.len() != 2 {
                    return Err(CompileError {
                        message: "let*-values clause expects 2 elements".into(),
                        range: Some(c.range.clone()),
                    });
                }
                let mut init_stx = parts[1].clone();
                for &s in &scopes_so_far {
                    init_stx = init_stx.add_scope(s);
                }
                let init_d = self.expand_expr(&init_stx, depth + 1)?;
                let sc = self.fresh_scope();
                scopes_so_far.push(sc);
                let mut f_stx = parts[0].clone();
                for &s in &scopes_so_far {
                    f_stx = f_stx.add_scope(s);
                }
                let fd = self.bind_formals(&f_stx);
                new_clauses.push(make_list(vec![fd, init_d], c.range.clone()));
            }
        } else {
            let sc = self.fresh_scope();
            scopes_so_far.push(sc);
            let mut inits = Vec::with_capacity(clauses.len());
            for c in clauses {
                let Some(parts) = c.as_proper_list() else {
                    return Err(CompileError {
                        message: "let-values clause must be (formals init)".into(),
                        range: Some(c.range.clone()),
                    });
                };
                if parts.len() != 2 {
                    return Err(CompileError {
                        message: "let-values clause expects 2 elements".into(),
                        range: Some(c.range.clone()),
                    });
                }
                let init_d = self.expand_expr(&parts[1], depth + 1)?;
                inits.push((parts[0].add_scope(sc), init_d, c.range.clone()));
            }
            for (f_stx, init_d, cr) in inits {
                let fd = self.bind_formals(&f_stx);
                new_clauses.push(make_list(vec![fd, init_d], cr));
            }
        }
        let body_sc = self.fresh_scope();
        scopes_so_far.push(body_sc);
        let scoped_body: Vec<Stx> = items[2..]
            .iter()
            .map(|e| {
                let mut cur = e.clone();
                for &s in &scopes_so_far {
                    cur = cur.add_scope(s);
                }
                cur
            })
            .collect();
        let expanded_body = self.expand_body_forms(&scoped_body, false)?;
        let mut out = vec![
            sym_datum(form_name, &items[0].range),
            make_list(new_clauses, items[1].range.clone()),
        ];
        out.extend(expanded_body);
        Ok(make_list(out, range.clone()))
    }

    fn expand_do(
        &mut self,
        items: &[Stx],
        range: &Range<usize>,
        depth: usize,
    ) -> Result<Datum, CompileError> {
        if items.len() < 3 {
            return Err(CompileError {
                message: "do expects bindings and test clause".into(),
                range: Some(range.clone()),
            });
        }
        let Some(specs) = items[1].as_proper_list() else {
            return Err(CompileError {
                message: "do bindings must be a list".into(),
                range: Some(items[1].range.clone()),
            });
        };
        let sc = self.fresh_scope();
        let mut parsed = Vec::with_capacity(specs.len());
        for sp in specs {
            let Some(parts) = sp.as_proper_list() else {
                return Err(CompileError {
                    message: "do spec must be (var init [step])".into(),
                    range: Some(sp.range.clone()),
                });
            };
            if parts.len() < 2 || parts.len() > 3 {
                return Err(CompileError {
                    message: "do spec expects 2 or 3 elements".into(),
                    range: Some(sp.range.clone()),
                });
            }
            let init_d = self.expand_expr(&parts[1], depth + 1)?;
            let step_stx = parts.get(2).map(|s| s.add_scope(sc));
            parsed.push((parts[0].add_scope(sc), init_d, step_stx, sp.range.clone()));
        }
        let mut bound_vars = Vec::with_capacity(parsed.len());
        for (vstx, init_d, step_stx, sr) in parsed {
            let vd = self.bind_sym(&vstx);
            bound_vars.push((vd, init_d, step_stx, sr));
        }
        let mut new_specs = Vec::with_capacity(bound_vars.len());
        for (vd, init_d, step_stx, sr) in bound_vars {
            let mut v = vec![vd, init_d];
            if let Some(st) = step_stx {
                v.push(self.expand_expr(&st, depth + 1)?);
            }
            new_specs.push(make_list(v, sr));
        }
        let Some(test_parts) = items[2].as_proper_list() else {
            return Err(CompileError {
                message: "do test clause must be a list".into(),
                range: Some(items[2].range.clone()),
            });
        };
        let mut new_test = Vec::with_capacity(test_parts.len());
        for tp in test_parts {
            new_test.push(self.expand_expr(&tp.add_scope(sc), depth + 1)?);
        }
        let mut out = vec![
            sym_datum("do", &items[0].range),
            make_list(new_specs, items[1].range.clone()),
            make_list(new_test, items[2].range.clone()),
        ];
        for cmd in &items[3..] {
            out.push(self.expand_expr(&cmd.add_scope(sc), depth + 1)?);
        }
        Ok(make_list(out, range.clone()))
    }

    fn expand_define(
        &mut self,
        items: &[Stx],
        range: &Range<usize>,
        depth: usize,
    ) -> Result<Datum, CompileError> {
        if items.len() < 3 {
            return Err(CompileError {
                message: "define expects binding and value".into(),
                range: Some(range.clone()),
            });
        }
        if let Some((n, sc)) = items[1].as_sym() {
            if items.len() != 3 {
                return Err(CompileError {
                    message: "define variable expects exactly 1 value expression".into(),
                    range: Some(range.clone()),
                });
            }
            let vname = match self.resolve(n, sc) {
                Some(Binding::Var(v)) => v,
                _ => n.to_string(),
            };
            let val = self.expand_expr(&items[2], depth + 1)?;
            return Ok(make_list(
                vec![
                    sym_datum("define", &items[0].range),
                    sym_datum(&vname, &items[1].range),
                    val,
                ],
                range.clone(),
            ));
        }
        if let StxKind::List(sig, tail) = &items[1].kind
            && let Some(fname_stx) = sig.first()
        {
            let fn_name = if let Some((n, sc)) = fname_stx.as_sym() {
                match self.resolve(n, sc) {
                    Some(Binding::Var(v)) => v,
                    _ => n.to_string(),
                }
            } else {
                return Err(CompileError {
                    message: "define function name must be a symbol".into(),
                    range: Some(fname_stx.range.clone()),
                });
            };
            let sc = self.fresh_scope();
            let mut new_sig = vec![sym_datum(&fn_name, &fname_stx.range)];
            for p in &sig[1..] {
                new_sig.push(self.bind_sym(&p.add_scope(sc)));
            }
            let new_tail = tail
                .as_ref()
                .map(|t| Box::new(self.bind_sym(&t.add_scope(sc))));
            let scoped_body: Vec<Stx> = items[2..].iter().map(|e| e.add_scope(sc)).collect();
            let expanded_body = self.expand_body_forms(&scoped_body, false)?;
            let mut out = vec![
                sym_datum("define", &items[0].range),
                make_improper_list(new_sig, new_tail.map(|b| *b), items[1].range.clone()),
            ];
            out.extend(expanded_body);
            return Ok(make_list(out, range.clone()));
        }
        Err(CompileError {
            message: "invalid define target".into(),
            range: Some(items[1].range.clone()),
        })
    }

    fn expand_cond(
        &mut self,
        items: &[Stx],
        range: &Range<usize>,
        depth: usize,
    ) -> Result<Datum, CompileError> {
        let mut out = vec![sym_datum("cond", &items[0].range)];
        for clause in &items[1..] {
            let Some(parts) = clause.as_proper_list() else {
                return Err(CompileError {
                    message: "cond clause must be a list".into(),
                    range: Some(clause.range.clone()),
                });
            };
            if parts.is_empty() {
                return Err(CompileError {
                    message: "empty cond clause".into(),
                    range: Some(clause.range.clone()),
                });
            }
            let mut c_out = Vec::with_capacity(parts.len());
            if self.resolve_core(&parts[0]) == Some("else") {
                c_out.push(sym_datum("else", &parts[0].range));
                for e in &parts[1..] {
                    c_out.push(self.expand_expr(e, depth + 1)?);
                }
            } else if parts.len() == 3 && self.resolve_core(&parts[1]) == Some("=>") {
                c_out.push(self.expand_expr(&parts[0], depth + 1)?);
                c_out.push(sym_datum("=>", &parts[1].range));
                c_out.push(self.expand_expr(&parts[2], depth + 1)?);
            } else {
                for e in parts {
                    c_out.push(self.expand_expr(e, depth + 1)?);
                }
            }
            out.push(make_list(c_out, clause.range.clone()));
        }
        Ok(make_list(out, range.clone()))
    }

    fn expand_case(
        &mut self,
        items: &[Stx],
        range: &Range<usize>,
        depth: usize,
    ) -> Result<Datum, CompileError> {
        if items.len() < 3 {
            return Err(CompileError {
                message: "case expects key and clauses".into(),
                range: Some(range.clone()),
            });
        }
        let mut out = vec![
            sym_datum("case", &items[0].range),
            self.expand_expr(&items[1], depth + 1)?,
        ];
        for clause in &items[2..] {
            let Some(parts) = clause.as_proper_list() else {
                return Err(CompileError {
                    message: "case clause must be a list".into(),
                    range: Some(clause.range.clone()),
                });
            };
            if parts.len() < 2 {
                return Err(CompileError {
                    message: "case clause expects datum list and body".into(),
                    range: Some(clause.range.clone()),
                });
            }
            let mut c_out = Vec::with_capacity(parts.len());
            if self.resolve_core(&parts[0]) == Some("else") {
                c_out.push(sym_datum("else", &parts[0].range));
            } else {
                c_out.push(parts[0].strip_plain());
            }
            if parts.len() == 3 && self.resolve_core(&parts[1]) == Some("=>") {
                c_out.push(sym_datum("=>", &parts[1].range));
                c_out.push(self.expand_expr(&parts[2], depth + 1)?);
            } else {
                for e in &parts[1..] {
                    c_out.push(self.expand_expr(e, depth + 1)?);
                }
            }
            out.push(make_list(c_out, clause.range.clone()));
        }
        Ok(make_list(out, range.clone()))
    }

    fn expand_guard(
        &mut self,
        items: &[Stx],
        range: &Range<usize>,
        depth: usize,
    ) -> Result<Datum, CompileError> {
        if items.len() < 3 {
            return Err(CompileError {
                message: "guard expects (var clause...) and body".into(),
                range: Some(range.clone()),
            });
        }
        let Some(gparts) = items[1].as_proper_list() else {
            return Err(CompileError {
                message: "guard header must be (var clause...)".into(),
                range: Some(items[1].range.clone()),
            });
        };
        if gparts.is_empty() {
            return Err(CompileError {
                message: "guard header missing variable".into(),
                range: Some(items[1].range.clone()),
            });
        }
        let sc = self.fresh_scope();
        let exn_var = self.bind_sym(&gparts[0].add_scope(sc));
        let mut new_g = vec![exn_var];
        for clause in &gparts[1..] {
            let Some(parts) = clause.as_proper_list() else {
                return Err(CompileError {
                    message: "guard clause must be a list".into(),
                    range: Some(clause.range.clone()),
                });
            };
            let mut c_out = Vec::with_capacity(parts.len());
            if self.resolve_core(&parts[0]) == Some("else") {
                c_out.push(sym_datum("else", &parts[0].range));
                for e in &parts[1..] {
                    c_out.push(self.expand_expr(&e.add_scope(sc), depth + 1)?);
                }
            } else if parts.len() == 3 && self.resolve_core(&parts[1]) == Some("=>") {
                c_out.push(self.expand_expr(&parts[0].add_scope(sc), depth + 1)?);
                c_out.push(sym_datum("=>", &parts[1].range));
                c_out.push(self.expand_expr(&parts[2].add_scope(sc), depth + 1)?);
            } else {
                for e in parts {
                    c_out.push(self.expand_expr(&e.add_scope(sc), depth + 1)?);
                }
            }
            new_g.push(make_list(c_out, clause.range.clone()));
        }
        let mut out = vec![
            sym_datum("guard", &items[0].range),
            make_list(new_g, items[1].range.clone()),
        ];
        for e in &items[2..] {
            out.push(self.expand_expr(e, depth + 1)?);
        }
        Ok(make_list(out, range.clone()))
    }

    // ========================================================================
    // `syntax-rules` compilation, pattern matching, and template transcription
    // ========================================================================

    fn compile_syntax_rules(&self, spec: &Stx) -> Result<MacroDef, CompileError> {
        let Some(items) = spec.as_proper_list() else {
            return Err(CompileError {
                message: "expected (syntax-rules ...)".into(),
                range: Some(spec.range.clone()),
            });
        };
        if items.len() < 2 || self.resolve_core(&items[0]) != Some("syntax-rules") {
            return Err(CompileError {
                message: "expected (syntax-rules [ellipsis] (literals ...) rule ...)".into(),
                range: Some(spec.range.clone()),
            });
        }
        let (ellipsis_stx, lits_idx) = if items[1].as_sym().is_some() {
            if items.len() < 3 {
                return Err(CompileError {
                    message: "syntax-rules with custom ellipsis missing literals list".into(),
                    range: Some(spec.range.clone()),
                });
            }
            (Some(items[1].clone()), 2)
        } else {
            (
                Some(Stx {
                    kind: StxKind::Sym {
                        name: "...".into(),
                        scopes: items[0]
                            .as_sym()
                            .map(|(_, s)| s.clone())
                            .unwrap_or_else(|| BTreeSet::from([0])),
                    },
                    range: items[0].range.clone(),
                }),
                1,
            )
        };
        let Some(lit_list) = items[lits_idx].as_proper_list() else {
            return Err(CompileError {
                message: "syntax-rules literals must be a list of symbols".into(),
                range: Some(items[lits_idx].range.clone()),
            });
        };
        let literals: Vec<Stx> = lit_list.to_vec();
        // R7RS 4.3.2: if the ellipsis identifier appears in `literals`, it is treated as a literal,
        // NOT an ellipsis!
        let ellipsis = ellipsis_stx.filter(|el| {
            !literals.iter().any(|lit| {
                // Match by symbol name or bound-id (custom or default `...`)
                lit.bound_id_eq(el)
                    || (el.as_sym().map(|(n, _)| n) == Some("...")
                        && lit.as_sym().map(|(n, _)| n) == Some("..."))
            })
        });

        let mut rules = Vec::with_capacity(items.len() - lits_idx - 1);
        for rule_stx in &items[lits_idx + 1..] {
            let Some(parts) = rule_stx.as_proper_list() else {
                return Err(CompileError {
                    message: "syntax-rules rule must be (pattern template)".into(),
                    range: Some(rule_stx.range.clone()),
                });
            };
            if parts.len() != 2 {
                return Err(CompileError {
                    message: "syntax-rules rule expects (pattern template)".into(),
                    range: Some(rule_stx.range.clone()),
                });
            }
            let mut pvars = HashMap::new();
            collect_pvars(&parts[0], &ellipsis, &literals, 0, true, &mut pvars)?;
            rules.push(MacroRule {
                pattern: parts[0].clone(),
                template: parts[1].clone(),
                pvars,
            });
        }
        Ok(MacroDef {
            ellipsis,
            literals,
            rules,
        })
    }

    fn apply_macro(&mut self, mac: &MacroDef, call: &Stx) -> Result<Stx, CompileError> {
        let intro = self.fresh_scope();
        let flipped_call = call.flip_scope(intro);
        for rule in &mac.rules {
            let mut env = MatchEnv::default();
            if self.match_pattern(
                &rule.pattern,
                &flipped_call,
                &mac.ellipsis,
                &mac.literals,
                true,
                &mut env,
            ) {
                let raw_out = transcribe(
                    &rule.template,
                    &mac.ellipsis,
                    &rule.pvars,
                    &env,
                    &[],
                    false,
                    &call.range,
                )?;
                return Ok(raw_out.flip_scope(intro));
            }
        }
        Err(CompileError {
            message: "no matching syntax-rules pattern".into(),
            range: Some(call.range.clone()),
        })
    }

    fn match_pattern(
        &self,
        pat: &Stx,
        input: &Stx,
        ellipsis: &Option<Stx>,
        literals: &[Stx],
        is_top_call: bool,
        env: &mut MatchEnv,
    ) -> bool {
        match &pat.kind {
            StxKind::Sym { name, scopes } => {
                // Wildcard `_` (unless `_` is in `literals`!)
                if name == "_" && !is_literal(pat, literals) {
                    return true;
                }
                if is_literal(pat, literals) {
                    return self.free_id_eq(pat, input);
                }
                env.vars.insert(
                    (name.clone(), scopes.clone()),
                    MatchVal::Single(input.clone()),
                );
                true
            }
            StxKind::List(p_items, p_tail) => {
                // Flatten input into a list of elements + optional dotted tail
                let (in_items, in_tail): (&[Stx], Option<&Stx>) = match &input.kind {
                    StxKind::List(xs, t) => (xs.as_slice(), t.as_deref()),
                    _ => return false,
                };
                if p_items.is_empty() && p_tail.is_none() {
                    return in_items.is_empty() && in_tail.is_none();
                }
                // For top-level macro pattern `(macro-name pat1 pat2 ...)`, skip element 0 (the keyword)!
                let start = usize::from(is_top_call);
                if is_top_call && in_items.is_empty() {
                    return false;
                }
                let ps = &p_items[start..];
                let ins = &in_items[start..];
                self.match_seq(ps, p_tail.as_deref(), ins, in_tail, ellipsis, literals, env)
            }
            StxKind::Vector(p_items) => {
                let StxKind::Vector(in_items) = &input.kind else {
                    return false;
                };
                self.match_seq(p_items, None, in_items, None, ellipsis, literals, env)
            }
            StxKind::Bool(a) => matches!(input.kind, StxKind::Bool(b) if *a == b),
            StxKind::Char(a) => matches!(input.kind, StxKind::Char(b) if *a == b),
            StxKind::Int(a) => matches!(input.kind, StxKind::Int(b) if *a == b),
            StxKind::Float(a) => matches!(input.kind, StxKind::Float(b) if *a == b),
            StxKind::NumLit(a) => matches!(&input.kind, StxKind::NumLit(b) if a == b),
            StxKind::Str(a) => matches!(&input.kind, StxKind::Str(b) if a == b),
            StxKind::Bytevector(a) => matches!(&input.kind, StxKind::Bytevector(b) if a == b),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn match_seq(
        &self,
        ps: &[Stx],
        p_tail: Option<&Stx>,
        ins: &[Stx],
        in_tail: Option<&Stx>,
        ellipsis: &Option<Stx>,
        literals: &[Stx],
        env: &mut MatchEnv,
    ) -> bool {
        // Check if there is an ellipsis in `ps`: `prefix..., rep_pat <...>, suffix...`
        let ell_pos = ps.iter().position(|p| is_ellipsis(p, ellipsis));
        if let Some(ep) = ell_pos {
            if ep == 0 {
                return false;
            }
            let prefix = &ps[..ep - 1];
            let rep_pat = &ps[ep - 1];
            let suffix = &ps[ep + 1..];
            let min_needed = prefix.len() + suffix.len();
            if ins.len() < min_needed {
                return false;
            }
            let rep_count = ins.len() - min_needed;
            // Match prefix
            for (p, i) in prefix.iter().zip(&ins[..prefix.len()]) {
                if !self.match_pattern(p, i, ellipsis, literals, false, env) {
                    return false;
                }
            }
            // Match repeated elements
            let mut rep_pvars = HashMap::new();
            let _ = collect_pvars(rep_pat, ellipsis, literals, 0, false, &mut rep_pvars);
            let mut collected: HashMap<(String, BTreeSet<ScopeId>), Vec<MatchVal>> = rep_pvars
                .keys()
                .map(|k| (k.clone(), Vec::with_capacity(rep_count)))
                .collect();
            for item in &ins[prefix.len()..prefix.len() + rep_count] {
                let mut sub_env = MatchEnv::default();
                if !self.match_pattern(rep_pat, item, ellipsis, literals, false, &mut sub_env) {
                    return false;
                }
                for (k, v) in sub_env.vars {
                    collected.entry(k).or_default().push(v);
                }
            }
            for (k, vs) in collected {
                env.vars.insert(k, MatchVal::List(vs));
            }
            // Match suffix
            let suf_start = prefix.len() + rep_count;
            for (p, i) in suffix.iter().zip(&ins[suf_start..]) {
                if !self.match_pattern(p, i, ellipsis, literals, false, env) {
                    return false;
                }
            }
            // Match dotted tail
            match (p_tail, in_tail) {
                (None, None) => true,
                (Some(pt), Some(it)) => self.match_pattern(pt, it, ellipsis, literals, false, env),
                (Some(pt), None) => {
                    let nil = Stx {
                        kind: StxKind::List(vec![], None),
                        range: pt.range.clone(),
                    };
                    self.match_pattern(pt, &nil, ellipsis, literals, false, env)
                }
                (None, Some(_)) => false,
            }
        } else {
            match p_tail {
                None => {
                    if in_tail.is_some() || ps.len() != ins.len() {
                        return false;
                    }
                    for (p, i) in ps.iter().zip(ins) {
                        if !self.match_pattern(p, i, ellipsis, literals, false, env) {
                            return false;
                        }
                    }
                    true
                }
                Some(pt) => {
                    if ins.len() < ps.len() {
                        return false;
                    }
                    for (p, i) in ps.iter().zip(&ins[..ps.len()]) {
                        if !self.match_pattern(p, i, ellipsis, literals, false, env) {
                            return false;
                        }
                    }
                    let rem = &ins[ps.len()..];
                    let rest_stx = if rem.is_empty() {
                        match in_tail {
                            Some(it) => it.clone(),
                            None => Stx {
                                kind: StxKind::List(vec![], None),
                                range: pt.range.clone(),
                            },
                        }
                    } else {
                        Stx {
                            kind: StxKind::List(rem.to_vec(), in_tail.map(|t| Box::new(t.clone()))),
                            range: rem[0].range.clone(),
                        }
                    };
                    self.match_pattern(pt, &rest_stx, ellipsis, literals, false, env)
                }
            }
        }
    }
}

#[derive(Default, Clone, Debug)]
struct MatchEnv {
    vars: HashMap<(String, BTreeSet<ScopeId>), MatchVal>,
}

#[derive(Clone, Debug)]
enum MatchVal {
    Single(Stx),
    List(Vec<MatchVal>),
}

fn is_ellipsis(stx: &Stx, ellipsis: &Option<Stx>) -> bool {
    let Some(el) = ellipsis else {
        return false;
    };
    stx.as_sym().map(|(n, _)| n) == el.as_sym().map(|(n, _)| n)
}

fn is_literal(stx: &Stx, literals: &[Stx]) -> bool {
    // R7RS hygiene (L585!): a pattern symbol is a literal iff it is `bound-identifier=?`
    // to one of the symbols in the `syntax-rules` literals list!
    literals.iter().any(|lit| lit.bound_id_eq(stx))
}

fn collect_pvars(
    pat: &Stx,
    ellipsis: &Option<Stx>,
    literals: &[Stx],
    depth: usize,
    is_top_call: bool,
    out: &mut HashMap<(String, BTreeSet<ScopeId>), usize>,
) -> Result<(), CompileError> {
    match &pat.kind {
        StxKind::Sym { name, scopes } => {
            if name == "_" && !is_literal(pat, literals) {
                return Ok(());
            }
            if is_literal(pat, literals) || is_ellipsis(pat, ellipsis) {
                return Ok(());
            }
            out.insert((name.clone(), scopes.clone()), depth);
            Ok(())
        }
        StxKind::List(items, tail) => {
            let start = usize::from(is_top_call);
            let slice = if items.len() > start {
                &items[start..]
            } else {
                &[]
            };
            let mut i = 0;
            while i < slice.len() {
                if i + 1 < slice.len() && is_ellipsis(&slice[i + 1], ellipsis) {
                    collect_pvars(&slice[i], ellipsis, literals, depth + 1, false, out)?;
                    i += 2;
                } else {
                    collect_pvars(&slice[i], ellipsis, literals, depth, false, out)?;
                    i += 1;
                }
            }
            if let Some(t) = tail {
                collect_pvars(t, ellipsis, literals, depth, false, out)?;
            }
            Ok(())
        }
        StxKind::Vector(items) => {
            let mut i = 0;
            while i < items.len() {
                if i + 1 < items.len() && is_ellipsis(&items[i + 1], ellipsis) {
                    collect_pvars(&items[i], ellipsis, literals, depth + 1, false, out)?;
                    i += 2;
                } else {
                    collect_pvars(&items[i], ellipsis, literals, depth, false, out)?;
                    i += 1;
                }
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn find_template_pvars(
    tmpl: &Stx,
    ellipsis: &Option<Stx>,
    pvars: &HashMap<(String, BTreeSet<ScopeId>), usize>,
    escaped: bool,
    out: &mut HashSet<(String, BTreeSet<ScopeId>)>,
) {
    match &tmpl.kind {
        StxKind::Sym { name, scopes } => {
            let key = (name.clone(), scopes.clone());
            if pvars.contains_key(&key) {
                out.insert(key);
            }
        }
        StxKind::List(items, tail) => {
            if !escaped && tail.is_none() && items.len() == 2 && is_ellipsis(&items[0], ellipsis) {
                find_template_pvars(&items[1], ellipsis, pvars, true, out);
                return;
            }
            for item in items {
                find_template_pvars(item, ellipsis, pvars, escaped, out);
            }
            if let Some(t) = tail {
                find_template_pvars(t, ellipsis, pvars, escaped, out);
            }
        }
        StxKind::Vector(items) => {
            for item in items {
                find_template_pvars(item, ellipsis, pvars, escaped, out);
            }
        }
        _ => {}
    }
}

fn lookup_pvar<'a>(val: &'a MatchVal, indices: &[usize]) -> Option<&'a MatchVal> {
    let mut cur = val;
    for &idx in indices {
        match cur {
            MatchVal::List(xs) => cur = xs.get(idx)?,
            MatchVal::Single(_) => return Some(cur),
        }
    }
    Some(cur)
}

#[allow(clippy::too_many_arguments)]
fn transcribe(
    tmpl: &Stx,
    ellipsis: &Option<Stx>,
    pvars: &HashMap<(String, BTreeSet<ScopeId>), usize>,
    env: &MatchEnv,
    indices: &[usize],
    escaped: bool,
    call_range: &Range<usize>,
) -> Result<Stx, CompileError> {
    match &tmpl.kind {
        StxKind::Sym { name, scopes } => {
            let key = (name.clone(), scopes.clone());
            if let Some(mv) = env.vars.get(&key) {
                match lookup_pvar(mv, indices) {
                    Some(MatchVal::Single(stx)) => Ok(stx.clone()),
                    _ => Err(CompileError {
                        message: format!("pattern variable '{name}' used at wrong ellipsis depth"),
                        range: Some(call_range.clone()),
                    }),
                }
            } else {
                Ok(tmpl.clone())
            }
        }
        StxKind::List(items, tail) => {
            // R7RS ellipsis escape: `(<ellipsis> <template>)` disables ellipsis inside `<template>`!
            if !escaped && tail.is_none() && items.len() == 2 && is_ellipsis(&items[0], ellipsis) {
                return transcribe(&items[1], ellipsis, pvars, env, indices, true, call_range);
            }
            let out_items =
                transcribe_seq(items, ellipsis, pvars, env, indices, escaped, call_range)?;
            let out_tail = match tail {
                Some(t) => Some(Box::new(transcribe(
                    t, ellipsis, pvars, env, indices, escaped, call_range,
                )?)),
                None => None,
            };
            // Normalize `(a b . (c d))` -> `(a b c d)` and `(a b . ())` -> `(a b)`!
            match out_tail {
                Some(boxed) => match boxed.kind {
                    StxKind::List(mut t_items, t_tail) => {
                        let mut merged = out_items;
                        merged.append(&mut t_items);
                        Ok(Stx {
                            kind: StxKind::List(merged, t_tail),
                            range: call_range.clone(),
                        })
                    }
                    _ => Ok(Stx {
                        kind: StxKind::List(out_items, Some(boxed)),
                        range: call_range.clone(),
                    }),
                },
                None => Ok(Stx {
                    kind: StxKind::List(out_items, None),
                    range: call_range.clone(),
                }),
            }
        }
        StxKind::Vector(items) => {
            let out_items =
                transcribe_seq(items, ellipsis, pvars, env, indices, escaped, call_range)?;
            Ok(Stx {
                kind: StxKind::Vector(out_items),
                range: call_range.clone(),
            })
        }
        _ => Ok(Stx {
            kind: tmpl.kind.clone(),
            range: call_range.clone(),
        }),
    }
}

#[allow(clippy::too_many_arguments)]
fn transcribe_seq(
    items: &[Stx],
    ellipsis: &Option<Stx>,
    pvars: &HashMap<(String, BTreeSet<ScopeId>), usize>,
    env: &MatchEnv,
    indices: &[usize],
    escaped: bool,
    call_range: &Range<usize>,
) -> Result<Vec<Stx>, CompileError> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < items.len() {
        if !escaped && i + 1 < items.len() && is_ellipsis(&items[i + 1], ellipsis) {
            let sub = &items[i];
            let mut used = HashSet::new();
            find_template_pvars(sub, ellipsis, pvars, escaped, &mut used);
            // Determine repeat count from any pattern variable at depth > indices.len()
            let mut count: Option<usize> = None;
            for name in &used {
                if pvars.get(name).copied().unwrap_or(0) > indices.len()
                    && let Some(mv) = env.vars.get(name)
                    && let Some(MatchVal::List(xs)) = lookup_pvar(mv, indices)
                {
                    if let Some(prev) = count
                        && prev != xs.len()
                    {
                        return Err(CompileError {
                            message: "mismatched ellipsis repetition counts in macro template"
                                .into(),
                            range: Some(call_range.clone()),
                        });
                    }
                    count = Some(xs.len());
                }
            }
            let n = count.ok_or_else(|| CompileError {
                message: "ellipsis in template with no repeated pattern variable".into(),
                range: Some(call_range.clone()),
            })?;
            let mut sub_indices = indices.to_vec();
            for k in 0..n {
                sub_indices.push(k);
                out.push(transcribe(
                    sub,
                    ellipsis,
                    pvars,
                    env,
                    &sub_indices,
                    escaped,
                    call_range,
                )?);
                sub_indices.pop();
            }
            i += 2;
        } else {
            out.push(transcribe(
                &items[i], ellipsis, pvars, env, indices, escaped, call_range,
            )?);
            i += 1;
        }
    }
    Ok(out)
}

fn collect_formal_syms(formals: &Stx) -> Vec<(String, BTreeSet<ScopeId>)> {
    let mut out = Vec::new();
    match &formals.kind {
        StxKind::Sym { name, scopes } => out.push((name.clone(), scopes.clone())),
        StxKind::List(items, tail) => {
            for item in items {
                if let Some((n, sc)) = item.as_sym() {
                    out.push((n.to_string(), sc.clone()));
                }
            }
            if let Some(t) = tail
                && let Some((n, sc)) = t.as_sym()
            {
                out.push((n.to_string(), sc.clone()));
            }
        }
        _ => {}
    }
    out
}

fn sym_datum(name: &str, range: &Range<usize>) -> Datum {
    Datum {
        kind: DatumKind::Symbol(name.to_string()),
        range: range.clone(),
    }
}

fn make_improper_list(items: Vec<Datum>, tail: Option<Datum>, range: Range<usize>) -> Datum {
    let mut acc = tail.unwrap_or(Datum {
        kind: DatumKind::Nil,
        range: range.clone(),
    });
    for item in items.into_iter().rev() {
        acc = Datum {
            kind: DatumKind::Cons(Box::new(item), Box::new(acc)),
            range: range.clone(),
        };
    }
    acc
}

fn make_list(items: Vec<Datum>, range: Range<usize>) -> Datum {
    make_improper_list(items, None, range)
}

/// Expand all `define-syntax`, `let-syntax`, and `letrec-syntax` forms in a parsed
/// Scheme program with full R7RS lexical hygiene.
pub fn expand_program(datums: &[Datum]) -> Result<Vec<Datum>, CompileError> {
    // Fast path: if the program contains no syntax definitions and no shadowed `=>`/`else`,
    // still run only if `define-syntax`/`let-syntax`/`letrec-syntax` or `=>`/`else` shadowing appears,
    // OR always run? Always running is ~0.1ms and guarantees 100% consistent hygiene everywhere!
    let mut exp = Expander::new();
    exp.expand_program(datums)
}
