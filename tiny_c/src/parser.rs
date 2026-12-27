//! Declarative ANSI C89 parser powered by `arbeto`.

use crate::ast::{
    AssignOp, BaseType, BinOp, Block, BlockItem, CProgram, EnumDef, EnumItem, Expr, ExprKind,
    ExternalDecl, FuncDef, FuncProto, Initializer, Param, Stmt, StmtKind, StructDef, StructField,
    SwitchClause, TypeSpec, TypedefDecl, UnaryOp, VarDecl,
};
use arbeto::{Grammar, SyntaxNode};
use std::fmt;
use std::ops::Range;
use std::sync::OnceLock;

mod generated {
    include!(concat!(env!("OUT_DIR"), "/parser.rs"));
}

/// The ANSI C89 grammar source, compiled once and cached for the process.
pub const GRAMMAR_SOURCE: &str = include_str!("tiny_c.arbeto");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub message: String,
    pub range: Range<usize>,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "parse error at bytes {}..{}: {}",
            self.range.start, self.range.end, self.message
        )
    }
}

impl std::error::Error for ParseError {}

/// Return the compiled `arbeto` C89 grammar.
pub fn compiled_grammar() -> &'static Grammar<'static> {
    static GRAMMAR: OnceLock<Grammar<'static>> = OnceLock::new();
    GRAMMAR.get_or_init(|| {
        Grammar::compile(GRAMMAR_SOURCE).expect("tiny_c.arbeto should compile and validate cleanly")
    })
}

/// Parse an ANSI C89 translation unit into a `CProgram`.
pub fn parse_program(source: &str) -> Result<CProgram, ParseError> {
    let parsed = generated::parse(source, 0)
        .or_else(|_| compiled_grammar().parser().parse("program", source, 0))
        .map_err(from_grammar_error)?;
    let root = parsed.matched().expect("matched program root");

    let mut items = Vec::new();
    for decl in root.children().filter(|c| c.is_rule("external-decl")) {
        match decl.element().alternative_name {
            Some("func_def") => {
                let n = req_rule(decl, "func-def");
                items.push(ExternalDecl::FuncDef(lower_func_def(n)?));
            }
            Some("func_proto") => {
                let n = req_rule(decl, "func-proto");
                items.push(ExternalDecl::FuncProto(lower_func_proto(n)?));
            }
            Some("struct_decl") => {
                let n = req_rule(decl, "struct-decl");
                items.push(ExternalDecl::StructDef(lower_struct_decl(n)?));
            }
            Some("enum_decl") => {
                let n = req_rule(decl, "enum-decl");
                items.push(ExternalDecl::EnumDef(lower_enum_decl(n)?));
            }
            Some("typedef_decl") => {
                let n = req_rule(decl, "typedef-decl");
                items.push(ExternalDecl::Typedef(lower_typedef_decl(n)?));
            }
            Some("global_var") => {
                let n = req_rule(decl, "global-var-decl");
                for vd in lower_var_decls(n)? {
                    items.push(ExternalDecl::GlobalVar(vd));
                }
            }
            _ => unreachable!("grammar guarantees valid external-decl alternative"),
        }
    }

    Ok(CProgram { items })
}

fn from_grammar_error(err: arbeto::ParseError<'_>) -> ParseError {
    let parts: Vec<String> = err.expected.iter().map(ToString::to_string).collect();
    ParseError {
        message: format!("expected {}", parts.join(", ")),
        range: err.span.start..err.span.end,
    }
}

fn span_range(node: SyntaxNode<'_, '_, '_>) -> Range<usize> {
    let s = node.span();
    s.start..s.end
}

fn req_binding<'t, 'g, 's>(node: SyntaxNode<'t, 'g, 's>, binding: &str) -> SyntaxNode<'t, 'g, 's> {
    node.child_by_binding(binding)
        .expect("grammar guarantees required binding")
}

fn req_rule<'t, 'g, 's>(node: SyntaxNode<'t, 'g, 's>, rule: &str) -> SyntaxNode<'t, 'g, 's> {
    node.child_by_rule(rule)
        .expect("grammar guarantees required rule")
}

fn lower_ident(node: SyntaxNode<'_, '_, '_>) -> String {
    node.text().trim().to_string()
}

fn lower_type_spec(node: SyntaxNode<'_, '_, '_>) -> TypeSpec {
    let base_node = req_binding(node, "base");
    let pointers = node
        .children()
        .filter(|c| c.element().binding_name == Some("ptrs"))
        .count();
    TypeSpec {
        base: lower_base_type(base_node),
        pointers,
    }
}

fn lower_cast_type(node: SyntaxNode<'_, '_, '_>) -> TypeSpec {
    let base_node = req_binding(node, "base");
    let pointers = node
        .children()
        .filter(|c| c.element().binding_name == Some("ptrs"))
        .count();
    TypeSpec {
        base: lower_base_type(base_node),
        pointers,
    }
}

fn lower_base_type(node: SyntaxNode<'_, '_, '_>) -> BaseType {
    match node.element().alternative_name {
        Some("void") => BaseType::Void,
        Some("struct_ref") => {
            let sr = req_rule(node, "struct-type-ref");
            BaseType::Struct(lower_ident(req_binding(sr, "name")))
        }
        Some("enum_ref") => {
            let er = req_rule(node, "enum-type-ref");
            BaseType::Enum(lower_ident(req_binding(er, "name")))
        }
        Some("typedef_name") => BaseType::TypedefName(lower_ident(req_rule(node, "ident"))),
        Some("signed_type") => {
            let st = req_rule(node, "signed-int-type");
            if let Some(sign_only) = st.child_by_binding("sign-only") {
                let signed = sign_only.element().alternative_name != Some("unsigned");
                return BaseType::Int { signed };
            }
            let signed = st
                .child_by_binding("sign")
                .map(|s| s.element().alternative_name != Some("unsigned"))
                .unwrap_or(true);
            let kind = req_binding(st, "kind");
            match kind.element().alternative_name {
                Some("char") => BaseType::Char { signed },
                Some("short") => BaseType::Short { signed },
                Some("long") => BaseType::Long { signed },
                Some("int") => BaseType::Int { signed },
                _ => unreachable!("grammar guarantees int-kind"),
            }
        }
        _ => unreachable!("grammar guarantees valid base-type"),
    }
}

fn lower_struct_decl(node: SyntaxNode<'_, '_, '_>) -> Result<StructDef, ParseError> {
    let name = lower_ident(req_binding(node, "name"));
    let mut fields = Vec::new();
    for fnode in node.children().filter(|c| c.is_rule("struct-field")) {
        let ty = lower_type_spec(req_binding(fnode, "ty"));
        let fname = lower_ident(req_binding(fnode, "name"));
        let mut array_dims = Vec::new();
        for arr in fnode
            .children()
            .filter(|c| c.element().binding_name == Some("arr"))
        {
            let dim = match arr.child_by_binding("size") {
                Some(sz) => Some(lower_assign_expr(sz)?),
                None => {
                    return Err(ParseError {
                        message: "struct array field requires a constant size".into(),
                        range: span_range(arr),
                    });
                }
            };
            array_dims.push(dim);
        }
        fields.push(StructField {
            ty,
            name: fname,
            array_dims,
            range: span_range(fnode),
        });
    }
    Ok(StructDef {
        name,
        fields,
        range: span_range(node),
    })
}

fn lower_enum_decl(node: SyntaxNode<'_, '_, '_>) -> Result<EnumDef, ParseError> {
    let name = node.child_by_binding("name").map(lower_ident);
    let mut items = Vec::new();
    let first = req_binding(node, "first");
    items.push(lower_enum_item(first)?);
    for tail in node.children().filter(|c| c.is_rule("enum-tail")) {
        items.push(lower_enum_item(req_binding(tail, "item"))?);
    }
    Ok(EnumDef {
        name,
        items,
        range: span_range(node),
    })
}

fn lower_enum_item(node: SyntaxNode<'_, '_, '_>) -> Result<EnumItem, ParseError> {
    let name = lower_ident(req_binding(node, "name"));
    let value = match node.child_by_binding("val") {
        Some(v) => Some(lower_assign_expr(req_binding(v, "expr"))?),
        None => None,
    };
    Ok(EnumItem {
        name,
        value,
        range: span_range(node),
    })
}

fn lower_typedef_decl(node: SyntaxNode<'_, '_, '_>) -> Result<TypedefDecl, ParseError> {
    let ty = lower_type_spec(req_binding(node, "ty"));
    let alias = lower_ident(req_binding(node, "alias"));
    let mut array_dims = Vec::new();
    for arr in node
        .children()
        .filter(|c| c.element().binding_name == Some("arr"))
    {
        let dim = match arr.child_by_binding("size") {
            Some(sz) => Some(lower_assign_expr(sz)?),
            None => None,
        };
        array_dims.push(dim);
    }
    Ok(TypedefDecl {
        ty,
        alias,
        array_dims,
        range: span_range(node),
    })
}

fn lower_param_list(node: Option<SyntaxNode<'_, '_, '_>>) -> Vec<Param> {
    let Some(plist) = node else {
        return Vec::new();
    };
    if plist.element().alternative_name == Some("void_params") {
        return Vec::new();
    }
    let mut params = Vec::new();
    if let Some(first) = plist.child_by_binding("first") {
        params.push(lower_param_decl(first));
    }
    for tail in plist.children().filter(|c| c.is_rule("param-tail")) {
        params.push(lower_param_decl(req_binding(tail, "param")));
    }
    params
}

fn lower_param_decl(node: SyntaxNode<'_, '_, '_>) -> Param {
    let mut ty = lower_type_spec(req_binding(node, "ty"));
    let name = node
        .child_by_binding("name")
        .map(lower_ident)
        .unwrap_or_default();
    let is_array = node.child_by_binding("arr").is_some();
    if is_array {
        ty.pointers += 1;
    }
    Param {
        ty,
        name,
        is_array,
        range: span_range(node),
    }
}

fn lower_func_proto(node: SyntaxNode<'_, '_, '_>) -> Result<FuncProto, ParseError> {
    let ret = lower_type_spec(req_binding(node, "ret"));
    let name = lower_ident(req_binding(node, "name"));
    let params = lower_param_list(node.child_by_binding("params"));
    Ok(FuncProto {
        ret,
        name,
        params,
        range: span_range(node),
    })
}

fn lower_func_def(node: SyntaxNode<'_, '_, '_>) -> Result<FuncDef, ParseError> {
    let ret = lower_type_spec(req_binding(node, "ret"));
    let name = lower_ident(req_binding(node, "name"));
    let params = lower_param_list(node.child_by_binding("params"));
    let body = lower_block(req_binding(node, "body"))?;
    Ok(FuncDef {
        ret,
        name,
        params,
        body,
        range: span_range(node),
    })
}

fn lower_var_decls(node: SyntaxNode<'_, '_, '_>) -> Result<Vec<VarDecl>, ParseError> {
    let base_ty = lower_type_spec(req_binding(node, "ty"));
    let mut out = Vec::new();
    let first = req_binding(node, "first");
    out.push(lower_single_declarator(base_ty.clone(), first)?);

    // For subsequent declarators like `int *a, *b;` or `int a, b;`, `base_ty.base`
    // is shared while `*` binds to each declarator.
    let shared_base = TypeSpec {
        base: base_ty.base,
        pointers: 0,
    };
    for tail in node.children().filter(|c| c.is_rule("var-decl-tail")) {
        let extra_ptrs = tail
            .children()
            .filter(|c| c.element().binding_name == Some("ptrs"))
            .count();
        let mut ty = shared_base.clone();
        ty.pointers = extra_ptrs;
        let decl = req_binding(tail, "decl");
        out.push(lower_single_declarator(ty, decl)?);
    }
    Ok(out)
}

fn lower_single_declarator(
    ty: TypeSpec,
    node: SyntaxNode<'_, '_, '_>,
) -> Result<VarDecl, ParseError> {
    let name = lower_ident(req_binding(node, "name"));
    let mut array_dims = Vec::new();
    for arr in node
        .children()
        .filter(|c| c.element().binding_name == Some("arr"))
    {
        let dim = match arr.child_by_binding("size") {
            Some(sz) => Some(lower_assign_expr(sz)?),
            None => None,
        };
        array_dims.push(dim);
    }
    let init = match node.child_by_binding("init") {
        Some(init_node) => {
            let val = req_binding(init_node, "value");
            Some(lower_initializer(val)?)
        }
        None => None,
    };
    Ok(VarDecl {
        ty,
        name,
        array_dims,
        init,
        range: span_range(node),
    })
}

fn lower_initializer(node: SyntaxNode<'_, '_, '_>) -> Result<Initializer, ParseError> {
    match node.element().alternative_name {
        Some("array_init") => {
            let mut items = vec![lower_assign_expr(req_binding(node, "first"))?];
            for tail in node.children().filter(|c| c.is_rule("init-tail")) {
                items.push(lower_assign_expr(req_binding(tail, "item"))?);
            }
            Ok(Initializer::List(items))
        }
        Some("expr_init") => Ok(Initializer::Expr(lower_assign_expr(req_binding(
            node, "expr",
        ))?)),
        _ => unreachable!("grammar guarantees valid initializer"),
    }
}

fn lower_block(node: SyntaxNode<'_, '_, '_>) -> Result<Block, ParseError> {
    let mut items = Vec::new();
    for item in node.children().filter(|c| c.is_rule("block-item")) {
        match item.element().alternative_name {
            Some("decl") => {
                let d = req_rule(item, "local-var-decl");
                items.push(BlockItem::Decl(lower_var_decls(d)?));
            }
            Some("stmt") => {
                let s = req_rule(item, "stmt");
                items.push(BlockItem::Stmt(Box::new(lower_stmt(s)?)));
            }
            _ => unreachable!("grammar guarantees valid block-item"),
        }
    }
    Ok(Block {
        items,
        range: span_range(node),
    })
}

fn lower_stmt(node: SyntaxNode<'_, '_, '_>) -> Result<Stmt, ParseError> {
    let range = span_range(node);
    let kind = match node.element().alternative_name {
        Some("compound") => StmtKind::Block(lower_block(req_rule(node, "compound-stmt"))?),
        Some("empty") => StmtKind::Empty,
        Some("expr") => {
            let es = req_rule(node, "expr-stmt");
            StmtKind::Expr(lower_expr(req_binding(es, "expr"))?)
        }
        Some("if") => {
            let ifs = req_rule(node, "if-stmt");
            let cond = lower_expr(req_binding(ifs, "cond"))?;
            let then_branch = Box::new(lower_stmt(req_binding(ifs, "then_branch"))?);
            let else_branch = match ifs.child_by_binding("else_branch") {
                Some(ec) => Some(Box::new(lower_stmt(req_binding(ec, "branch"))?)),
                None => None,
            };
            StmtKind::If {
                cond,
                then_branch,
                else_branch,
            }
        }
        Some("while") => {
            let ws = req_rule(node, "while-stmt");
            StmtKind::While {
                cond: lower_expr(req_binding(ws, "cond"))?,
                body: Box::new(lower_stmt(req_binding(ws, "body"))?),
            }
        }
        Some("do_while") => {
            let dw = req_rule(node, "do-while-stmt");
            StmtKind::DoWhile {
                body: Box::new(lower_stmt(req_binding(dw, "body"))?),
                cond: lower_expr(req_binding(dw, "cond"))?,
            }
        }
        Some("for") => {
            let fs = req_rule(node, "for-stmt");
            let init = match fs.child_by_binding("init") {
                Some(i) => Some(lower_expr(req_rule(i, "expr"))?),
                None => None,
            };
            let cond = match fs.child_by_binding("cond") {
                Some(c) => Some(lower_expr(c)?),
                None => None,
            };
            let step = match fs.child_by_binding("step") {
                Some(s) => Some(lower_expr(s)?),
                None => None,
            };
            StmtKind::For {
                init,
                cond,
                step,
                body: Box::new(lower_stmt(req_binding(fs, "body"))?),
            }
        }
        Some("switch") => {
            let sw = req_rule(node, "switch-stmt");
            let cond = lower_expr(req_binding(sw, "cond"))?;
            let mut clauses = Vec::new();
            for cl in sw.children().filter(|c| c.is_rule("switch-clause")) {
                let crange = span_range(cl);
                let mut stmts = Vec::new();
                for st in cl.children().filter(|c| c.is_rule("stmt")) {
                    stmts.push(lower_stmt(st)?);
                }
                match cl.element().alternative_name {
                    Some("case") => clauses.push(SwitchClause::Case {
                        value: lower_assign_expr(req_binding(cl, "val"))?,
                        stmts,
                        range: crange,
                    }),
                    Some("default") => clauses.push(SwitchClause::Default {
                        stmts,
                        range: crange,
                    }),
                    _ => unreachable!("grammar guarantees valid switch-clause"),
                }
            }
            StmtKind::Switch { cond, clauses }
        }
        Some("return") => {
            let rs = req_rule(node, "return-stmt");
            let val = match rs.child_by_binding("val") {
                Some(v) => Some(lower_expr(v)?),
                None => None,
            };
            StmtKind::Return(val)
        }
        Some("break") => StmtKind::Break,
        Some("continue") => StmtKind::Continue,
        Some("goto") => {
            let gs = req_rule(node, "goto-stmt");
            StmtKind::Goto(lower_ident(req_binding(gs, "target")))
        }
        Some("label") => {
            let ls = req_rule(node, "label-stmt");
            StmtKind::Label {
                name: lower_ident(req_binding(ls, "name")),
                body: Box::new(lower_stmt(req_binding(ls, "body"))?),
            }
        }
        _ => unreachable!("grammar guarantees valid stmt"),
    };
    Ok(Stmt { kind, range })
}

fn lower_expr(node: SyntaxNode<'_, '_, '_>) -> Result<Expr, ParseError> {
    let mut acc = lower_assign_expr(req_binding(node, "first"))?;
    for tail in node.children().filter(|c| c.is_rule("comma-tail")) {
        let rhs = lower_assign_expr(req_binding(tail, "rhs"))?;
        let range = acc.range.start..rhs.range.end;
        acc = Expr {
            kind: ExprKind::Binary {
                op: BinOp::Comma,
                lhs: Box::new(acc),
                rhs: Box::new(rhs),
            },
            range,
        };
    }
    Ok(acc)
}

fn lower_assign_expr(node: SyntaxNode<'_, '_, '_>) -> Result<Expr, ParseError> {
    match node.element().alternative_name {
        Some("assign") => {
            let lhs = lower_unary_expr(req_binding(node, "lhs"))?;
            let op_node = req_binding(node, "op");
            let op = match op_node.element().alternative_name {
                Some("eq") => AssignOp::Eq,
                Some("add_eq") => AssignOp::AddEq,
                Some("sub_eq") => AssignOp::SubEq,
                Some("mul_eq") => AssignOp::MulEq,
                Some("div_eq") => AssignOp::DivEq,
                Some("mod_eq") => AssignOp::ModEq,
                Some("shl_eq") => AssignOp::ShlEq,
                Some("shr_eq") => AssignOp::ShrEq,
                Some("and_eq") => AssignOp::AndEq,
                Some("xor_eq") => AssignOp::XorEq,
                Some("or_eq") => AssignOp::OrEq,
                _ => unreachable!("grammar guarantees valid assign-op"),
            };
            let rhs = lower_assign_expr(req_binding(node, "rhs"))?;
            Ok(Expr {
                range: span_range(node),
                kind: ExprKind::Assign {
                    op,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
            })
        }
        Some("cond") => lower_cond_expr(req_rule(node, "cond-expr")),
        _ => unreachable!("grammar guarantees valid assign-expr"),
    }
}

fn lower_cond_expr(node: SyntaxNode<'_, '_, '_>) -> Result<Expr, ParseError> {
    match node.element().alternative_name {
        Some("ternary") => Ok(Expr {
            range: span_range(node),
            kind: ExprKind::Ternary {
                cond: Box::new(lower_log_or(req_binding(node, "cond"))?),
                then_e: Box::new(lower_expr(req_binding(node, "then_e"))?),
                else_e: Box::new(lower_cond_expr(req_binding(node, "else_e"))?),
            },
        }),
        Some("plain") => lower_log_or(req_rule(node, "log-or-expr")),
        _ => unreachable!("grammar guarantees valid cond-expr"),
    }
}

fn lower_log_or(node: SyntaxNode<'_, '_, '_>) -> Result<Expr, ParseError> {
    match node.element().alternative_name {
        Some("or") => Ok(Expr {
            range: span_range(node),
            kind: ExprKind::Binary {
                op: BinOp::LogOr,
                lhs: Box::new(lower_log_or(req_binding(node, "lhs"))?),
                rhs: Box::new(lower_log_and(req_binding(node, "rhs"))?),
            },
        }),
        Some("term") => lower_log_and(req_rule(node, "log-and-expr")),
        _ => unreachable!(),
    }
}

fn lower_log_and(node: SyntaxNode<'_, '_, '_>) -> Result<Expr, ParseError> {
    match node.element().alternative_name {
        Some("and") => Ok(Expr {
            range: span_range(node),
            kind: ExprKind::Binary {
                op: BinOp::LogAnd,
                lhs: Box::new(lower_log_and(req_binding(node, "lhs"))?),
                rhs: Box::new(lower_bit_or(req_binding(node, "rhs"))?),
            },
        }),
        Some("term") => lower_bit_or(req_rule(node, "bit-or-expr")),
        _ => unreachable!(),
    }
}

fn lower_bit_or(node: SyntaxNode<'_, '_, '_>) -> Result<Expr, ParseError> {
    match node.element().alternative_name {
        Some("bitor") => Ok(Expr {
            range: span_range(node),
            kind: ExprKind::Binary {
                op: BinOp::BitOr,
                lhs: Box::new(lower_bit_or(req_binding(node, "lhs"))?),
                rhs: Box::new(lower_bit_xor(req_binding(node, "rhs"))?),
            },
        }),
        Some("term") => lower_bit_xor(req_rule(node, "bit-xor-expr")),
        _ => unreachable!(),
    }
}

fn lower_bit_xor(node: SyntaxNode<'_, '_, '_>) -> Result<Expr, ParseError> {
    match node.element().alternative_name {
        Some("bitxor") => Ok(Expr {
            range: span_range(node),
            kind: ExprKind::Binary {
                op: BinOp::BitXor,
                lhs: Box::new(lower_bit_xor(req_binding(node, "lhs"))?),
                rhs: Box::new(lower_bit_and(req_binding(node, "rhs"))?),
            },
        }),
        Some("term") => lower_bit_and(req_rule(node, "bit-and-expr")),
        _ => unreachable!(),
    }
}

fn lower_bit_and(node: SyntaxNode<'_, '_, '_>) -> Result<Expr, ParseError> {
    match node.element().alternative_name {
        Some("bitand") => Ok(Expr {
            range: span_range(node),
            kind: ExprKind::Binary {
                op: BinOp::BitAnd,
                lhs: Box::new(lower_bit_and(req_binding(node, "lhs"))?),
                rhs: Box::new(lower_eq_expr(req_binding(node, "rhs"))?),
            },
        }),
        Some("term") => lower_eq_expr(req_rule(node, "eq-expr")),
        _ => unreachable!(),
    }
}

fn lower_eq_expr(node: SyntaxNode<'_, '_, '_>) -> Result<Expr, ParseError> {
    match node.element().alternative_name {
        Some("eq") => {
            let op = match req_binding(node, "op").element().alternative_name {
                Some("eq") => BinOp::Eq,
                Some("ne") => BinOp::Ne,
                _ => unreachable!(),
            };
            Ok(Expr {
                range: span_range(node),
                kind: ExprKind::Binary {
                    op,
                    lhs: Box::new(lower_eq_expr(req_binding(node, "lhs"))?),
                    rhs: Box::new(lower_rel_expr(req_binding(node, "rhs"))?),
                },
            })
        }
        Some("term") => lower_rel_expr(req_rule(node, "rel-expr")),
        _ => unreachable!(),
    }
}

fn lower_rel_expr(node: SyntaxNode<'_, '_, '_>) -> Result<Expr, ParseError> {
    match node.element().alternative_name {
        Some("rel") => {
            let op = match req_binding(node, "op").element().alternative_name {
                Some("lt") => BinOp::Lt,
                Some("le") => BinOp::Le,
                Some("gt") => BinOp::Gt,
                Some("ge") => BinOp::Ge,
                _ => unreachable!(),
            };
            Ok(Expr {
                range: span_range(node),
                kind: ExprKind::Binary {
                    op,
                    lhs: Box::new(lower_rel_expr(req_binding(node, "lhs"))?),
                    rhs: Box::new(lower_shift_expr(req_binding(node, "rhs"))?),
                },
            })
        }
        Some("term") => lower_shift_expr(req_rule(node, "shift-expr")),
        _ => unreachable!(),
    }
}

fn lower_shift_expr(node: SyntaxNode<'_, '_, '_>) -> Result<Expr, ParseError> {
    match node.element().alternative_name {
        Some("shift") => {
            let op = match req_binding(node, "op").element().alternative_name {
                Some("shl") => BinOp::Shl,
                Some("shr") => BinOp::Shr,
                _ => unreachable!(),
            };
            Ok(Expr {
                range: span_range(node),
                kind: ExprKind::Binary {
                    op,
                    lhs: Box::new(lower_shift_expr(req_binding(node, "lhs"))?),
                    rhs: Box::new(lower_add_expr(req_binding(node, "rhs"))?),
                },
            })
        }
        Some("term") => lower_add_expr(req_rule(node, "add-expr")),
        _ => unreachable!(),
    }
}

fn lower_add_expr(node: SyntaxNode<'_, '_, '_>) -> Result<Expr, ParseError> {
    match node.element().alternative_name {
        Some("add") => {
            let op = match req_binding(node, "op").element().alternative_name {
                Some("plus") => BinOp::Add,
                Some("minus") => BinOp::Sub,
                _ => unreachable!(),
            };
            Ok(Expr {
                range: span_range(node),
                kind: ExprKind::Binary {
                    op,
                    lhs: Box::new(lower_add_expr(req_binding(node, "lhs"))?),
                    rhs: Box::new(lower_mul_expr(req_binding(node, "rhs"))?),
                },
            })
        }
        Some("term") => lower_mul_expr(req_rule(node, "mul-expr")),
        _ => unreachable!(),
    }
}

fn lower_mul_expr(node: SyntaxNode<'_, '_, '_>) -> Result<Expr, ParseError> {
    match node.element().alternative_name {
        Some("mul") => {
            let op = match req_binding(node, "op").element().alternative_name {
                Some("star") => BinOp::Mul,
                Some("slash") => BinOp::Div,
                Some("percent") => BinOp::Mod,
                _ => unreachable!(),
            };
            Ok(Expr {
                range: span_range(node),
                kind: ExprKind::Binary {
                    op,
                    lhs: Box::new(lower_mul_expr(req_binding(node, "lhs"))?),
                    rhs: Box::new(lower_cast_expr(req_binding(node, "rhs"))?),
                },
            })
        }
        Some("term") => lower_cast_expr(req_rule(node, "cast-expr")),
        _ => unreachable!(),
    }
}

fn lower_cast_expr(node: SyntaxNode<'_, '_, '_>) -> Result<Expr, ParseError> {
    match node.element().alternative_name {
        Some("cast") => Ok(Expr {
            range: span_range(node),
            kind: ExprKind::Cast {
                ty: lower_cast_type(req_binding(node, "ty")),
                value: Box::new(lower_cast_expr(req_binding(node, "val"))?),
            },
        }),
        Some("unary") => lower_unary_expr(req_rule(node, "unary-expr")),
        _ => unreachable!(),
    }
}

fn lower_unary_expr(node: SyntaxNode<'_, '_, '_>) -> Result<Expr, ParseError> {
    let range = span_range(node);
    match node.element().alternative_name {
        Some("sizeof") => {
            let sz = req_rule(node, "sizeof-expr");
            let kind = match sz.element().alternative_name {
                Some("sizeof_type") => ExprKind::SizeofType(lower_cast_type(req_binding(sz, "ty"))),
                Some("sizeof_expr") => {
                    ExprKind::SizeofExpr(Box::new(lower_expr(req_binding(sz, "expr"))?))
                }
                Some("sizeof_unary") => {
                    ExprKind::SizeofExpr(Box::new(lower_unary_expr(req_binding(sz, "operand"))?))
                }
                _ => unreachable!(),
            };
            Ok(Expr { kind, range })
        }
        Some("pre_inc") => Ok(Expr {
            range,
            kind: ExprKind::Unary {
                op: UnaryOp::PreInc,
                operand: Box::new(lower_unary_expr(req_binding(node, "operand"))?),
            },
        }),
        Some("pre_dec") => Ok(Expr {
            range,
            kind: ExprKind::Unary {
                op: UnaryOp::PreDec,
                operand: Box::new(lower_unary_expr(req_binding(node, "operand"))?),
            },
        }),
        Some("unary") => {
            let op = match req_binding(node, "op").element().alternative_name {
                Some("addr") => UnaryOp::Addr,
                Some("deref") => UnaryOp::Deref,
                Some("pos") => UnaryOp::Pos,
                Some("neg") => UnaryOp::Neg,
                Some("bitnot") => UnaryOp::BitNot,
                Some("lognot") => UnaryOp::LogNot,
                _ => unreachable!(),
            };
            Ok(Expr {
                range,
                kind: ExprKind::Unary {
                    op,
                    operand: Box::new(lower_cast_expr(req_binding(node, "operand"))?),
                },
            })
        }
        Some("postfix") => lower_postfix_expr(req_rule(node, "postfix-expr")),
        _ => unreachable!(),
    }
}

fn lower_postfix_expr(node: SyntaxNode<'_, '_, '_>) -> Result<Expr, ParseError> {
    let mut acc = lower_primary(req_binding(node, "base"))?;
    for op in node.children().filter(|c| c.is_rule("postfix-op")) {
        let end = op.span().end;
        let range = acc.range.start..end;
        match op.element().alternative_name {
            Some("call") => {
                let mut args = Vec::new();
                if let Some(alist) = op.child_by_binding("args") {
                    args.push(lower_assign_expr(req_binding(alist, "first"))?);
                    for tail in alist.children().filter(|c| c.is_rule("arg-tail")) {
                        args.push(lower_assign_expr(req_binding(tail, "arg"))?);
                    }
                }
                acc = match acc.kind {
                    ExprKind::Ident(callee) => Expr {
                        kind: ExprKind::Call { callee, args },
                        range,
                    },
                    _ => Expr {
                        kind: ExprKind::IndirectCall {
                            callee: Box::new(acc),
                            args,
                        },
                        range,
                    },
                };
            }
            Some("index") => {
                let index = lower_expr(req_binding(op, "idx"))?;
                acc = Expr {
                    kind: ExprKind::Index {
                        base: Box::new(acc),
                        index: Box::new(index),
                    },
                    range,
                };
            }
            Some("dot") => {
                let field = lower_ident(req_binding(op, "field"));
                acc = Expr {
                    kind: ExprKind::Member {
                        base: Box::new(acc),
                        field,
                        via_ptr: false,
                    },
                    range,
                };
            }
            Some("arrow") => {
                let field = lower_ident(req_binding(op, "field"));
                acc = Expr {
                    kind: ExprKind::Member {
                        base: Box::new(acc),
                        field,
                        via_ptr: true,
                    },
                    range,
                };
            }
            Some("post_inc") => {
                acc = Expr {
                    kind: ExprKind::Unary {
                        op: UnaryOp::PostInc,
                        operand: Box::new(acc),
                    },
                    range,
                };
            }
            Some("post_dec") => {
                acc = Expr {
                    kind: ExprKind::Unary {
                        op: UnaryOp::PostDec,
                        operand: Box::new(acc),
                    },
                    range,
                };
            }
            _ => unreachable!(),
        }
    }
    Ok(acc)
}

fn lower_primary(node: SyntaxNode<'_, '_, '_>) -> Result<Expr, ParseError> {
    let range = span_range(node);
    match node.element().alternative_name {
        Some("paren") => lower_expr(req_binding(node, "inner")),
        Some("hex") => {
            let raw = req_rule(node, "hex-number").text().trim();
            let digits = raw
                .trim_start_matches("0x")
                .trim_start_matches("0X")
                .trim_end_matches(['u', 'U', 'l', 'L']);
            let val = u64::from_str_radix(digits, 16).map_err(|_| ParseError {
                message: format!("invalid hexadecimal integer literal: {raw}"),
                range: range.clone(),
            })?;
            Ok(Expr {
                kind: ExprKind::IntLit(val as i64),
                range,
            })
        }
        Some("int") => {
            let raw = req_rule(node, "int-number").text().trim();
            let digits = raw.trim_end_matches(['u', 'U', 'l', 'L']);
            let val = if digits.len() > 1 && digits.starts_with('0') {
                u64::from_str_radix(digits, 8)
            } else {
                digits.parse::<u64>()
            }
            .map_err(|_| ParseError {
                message: format!("invalid integer literal: {raw}"),
                range: range.clone(),
            })?;
            Ok(Expr {
                kind: ExprKind::IntLit(val as i64),
                range,
            })
        }
        Some("char") => {
            let raw = req_rule(node, "char-literal").text().trim();
            let inner = &raw[1..raw.len() - 1];
            let ch = unescape_char(inner, &range)?;
            Ok(Expr {
                kind: ExprKind::IntLit(i64::from(ch)),
                range,
            })
        }
        Some("string") => {
            let sl = req_rule(node, "string-literal");
            let mut out = String::new();
            for part in sl.children().filter(|c| c.is_rule("string-part")) {
                let raw = part.text().trim();
                let inner = &raw[1..raw.len() - 1];
                unescape_into(inner, &mut out, &range)?;
            }
            Ok(Expr {
                kind: ExprKind::StringLit(out),
                range,
            })
        }
        Some("ident") => Ok(Expr {
            kind: ExprKind::Ident(lower_ident(req_rule(node, "ident"))),
            range,
        }),
        _ => unreachable!("grammar guarantees valid primary"),
    }
}

fn unescape_char(s: &str, range: &Range<usize>) -> Result<u8, ParseError> {
    let mut tmp = String::new();
    unescape_into(s, &mut tmp, range)?;
    tmp.chars()
        .next()
        .map(|c| c as u8)
        .ok_or_else(|| ParseError {
            message: "empty character literal".into(),
            range: range.clone(),
        })
}

fn unescape_into(s: &str, out: &mut String, range: &Range<usize>) -> Result<(), ParseError> {
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('x') => {
                    let mut hex = String::new();
                    while let Some(&next) = chars.peek() {
                        if next.is_ascii_hexdigit() && hex.len() < 2 {
                            hex.push(next);
                            chars.next();
                        } else {
                            break;
                        }
                    }
                    let v = u8::from_str_radix(&hex, 16).map_err(|_| ParseError {
                        message: format!("invalid hex escape: \\x{hex}"),
                        range: range.clone(),
                    })?;
                    out.push(v as char);
                }
                Some(d @ '0'..='7') => {
                    let mut oct = String::new();
                    oct.push(d);
                    while let Some(&next) = chars.peek() {
                        if matches!(next, '0'..='7') && oct.len() < 3 {
                            oct.push(next);
                            chars.next();
                        } else {
                            break;
                        }
                    }
                    let v = u8::from_str_radix(&oct, 8).unwrap_or(0);
                    out.push(v as char);
                }
                Some('\\') => out.push('\\'),
                Some('\'') => out.push('\''),
                Some('"') => out.push('"'),
                Some('a') => out.push('\x07'),
                Some('b') => out.push('\x08'),
                Some('f') => out.push('\x0C'),
                Some('v') => out.push('\x0B'),
                Some(other) => {
                    return Err(ParseError {
                        message: format!("unsupported escape sequence: \\{other}"),
                        range: range.clone(),
                    });
                }
                None => {
                    return Err(ParseError {
                        message: "unterminated escape sequence".into(),
                        range: range.clone(),
                    });
                }
            }
        } else {
            out.push(c);
        }
    }
    Ok(())
}
