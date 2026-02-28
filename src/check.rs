// Bidirectional type checker.
//
// Two judgements, no inference:
//   synth(Γ, e) ⇒ T   — synthesise a type from the expression.
//   check(Γ, e, T)     — verify that the expression has type T.

use std::collections::HashMap;

use lasso::{Rodeo, Spur};

use crate::ast::{DefineValue, Document, Expr, Item, Ty};
use crate::lex::Span;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeError {
    Mismatch {
        span: Span,
        expected: Ty,
        actual: Ty,
    },
    Unbound {
        span: Span,
        name: String,
    },
    NotAFunction {
        span: Span,
        actual: Ty,
    },
    ArityMismatch {
        span: Span,
        expected: usize,
        actual: usize,
    },
    AnnotationRequired {
        span: Span,
    },
}

impl std::fmt::Display for TypeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TypeError::Mismatch {
                expected, actual, ..
            } => {
                write!(f, "type mismatch: expected {expected}, found {actual}")
            }
            TypeError::Unbound { name, .. } => write!(f, "unbound identifier: {name}"),
            TypeError::NotAFunction { actual, .. } => {
                write!(f, "expected a function, found {actual}")
            }
            TypeError::ArityMismatch {
                expected, actual, ..
            } => {
                write!(f, "expected {expected} arguments, found {actual}")
            }
            TypeError::AnnotationRequired { .. } => {
                write!(f, "type annotation required (no inference)")
            }
        }
    }
}

/// Typing context (Γ) with lexical scoping.
#[derive(Debug, Clone)]
pub struct Ctx {
    scopes: Vec<HashMap<String, Ty>>,
}

impl Ctx {
    pub fn new() -> Self {
        Self {
            scopes: vec![HashMap::new()],
        }
    }

    pub fn with_builtins() -> Self {
        let mut ctx = Self::new();
        ctx.register_builtins();
        ctx
    }

    pub fn bind(&mut self, name: impl Into<String>, ty: Ty) {
        self.scopes.last_mut().unwrap().insert(name.into(), ty);
    }

    pub fn lookup(&self, name: &str) -> Option<&Ty> {
        self.scopes.iter().rev().find_map(|s| s.get(name))
    }

    pub fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    pub fn pop_scope(&mut self) {
        if self.scopes.len() > 1 {
            self.scopes.pop();
        }
    }

    fn register_builtins(&mut self) {
        use Ty::*;

        let int_bin = Fun {
            params: vec![Int, Int],
            ret: Box::new(Int),
        };
        for op in ["+", "-", "*", "/", "mod"] {
            self.bind(op, int_bin.clone());
        }

        let float_bin = Fun {
            params: vec![Float, Float],
            ret: Box::new(Float),
        };
        for op in ["+.", "-.", "*.", "/."] {
            self.bind(op, float_bin.clone());
        }

        let int_cmp = Fun {
            params: vec![Int, Int],
            ret: Box::new(Bool),
        };
        for op in ["<", ">", "<=", ">=", "=", "!="] {
            self.bind(op, int_cmp.clone());
        }

        self.bind(
            "and",
            Fun {
                params: vec![Bool, Bool],
                ret: Box::new(Bool),
            },
        );
        self.bind(
            "or",
            Fun {
                params: vec![Bool, Bool],
                ret: Box::new(Bool),
            },
        );
        self.bind(
            "not",
            Fun {
                params: vec![Bool],
                ret: Box::new(Bool),
            },
        );

        self.bind(
            "concat",
            Fun {
                params: vec![Str, Str],
                ret: Box::new(Str),
            },
        );
        self.bind(
            "string-length",
            Fun {
                params: vec![Str],
                ret: Box::new(Int),
            },
        );
        self.bind(
            "symbol->string",
            Fun {
                params: vec![Symbol],
                ret: Box::new(Str),
            },
        );
        self.bind(
            "string->symbol",
            Fun {
                params: vec![Str],
                ret: Box::new(Symbol),
            },
        );
        self.bind(
            "display",
            Fun {
                params: vec![Str],
                ret: Box::new(Str),
            },
        );

        // DOM-producing builtins
        self.bind(
            "link",
            Fun {
                params: vec![Str, Str],
                ret: Box::new(Node),
            },
        );
        self.bind(
            "image",
            Fun {
                params: vec![Str, Str],
                ret: Box::new(Node),
            },
        );
        self.bind(
            "heading",
            Fun {
                params: vec![Int, Str],
                ret: Box::new(Node),
            },
        );
        self.bind(
            "bold",
            Fun {
                params: vec![Str],
                ret: Box::new(Node),
            },
        );
        self.bind(
            "italic",
            Fun {
                params: vec![Str],
                ret: Box::new(Node),
            },
        );
        self.bind(
            "code",
            Fun {
                params: vec![Str],
                ret: Box::new(Node),
            },
        );
        self.bind(
            "include",
            Fun {
                params: vec![Str],
                ret: Box::new(Node),
            },
        );
        self.bind(
            "import",
            Fun {
                params: vec![Str],
                ret: Box::new(Node),
            },
        );

        // Boolean literals
        self.bind("true", Bool);
        self.bind("false", Bool);
    }
}

impl Default for Ctx {
    fn default() -> Self {
        Self::new()
    }
}

pub struct Checker<'r> {
    pub ctx: Ctx,
    pub errors: Vec<TypeError>,
    rodeo: &'r Rodeo,
}

pub fn check_document(doc: &Document, rodeo: &Rodeo, ctx: Ctx) -> (Ctx, Vec<TypeError>) {
    let mut c = Checker {
        ctx,
        errors: Vec::new(),
        rodeo,
    };
    c.check_doc(doc);
    (c.ctx, c.errors)
}

impl<'r> Checker<'r> {
    fn resolve(&self, spur: &Spur) -> &str {
        self.rodeo.resolve(spur)
    }

    fn err(&mut self, e: TypeError) {
        self.errors.push(e);
    }

    fn check_doc(&mut self, doc: &Document) {
        for item in &doc.items {
            match item {
                Item::Directive { .. } | Item::Text { .. } | Item::Error(_) => {}
                Item::Use { .. } => {
                    // Imports are resolved by the resolve pass before checking.
                }
                Item::Expr(expr) => {
                    let _ = self.synth(expr);
                }
                Item::Define {
                    name,
                    ty,
                    value,
                    span,
                } => {
                    self.check_define(*name, ty.as_ref(), value, *span);
                }
            }
        }
    }

    fn check_define(
        &mut self,
        name: Spur,
        declared_ty: Option<&Ty>,
        value: &DefineValue,
        _span: Span,
    ) {
        let name_str = self.resolve(&name).to_string();
        match value {
            DefineValue::Expr(expr) => {
                let inferred = self.synth(expr);
                if let Some(expected) = declared_ty {
                    if *expected != Ty::Error && inferred != Ty::Error && inferred != *expected {
                        self.err(TypeError::Mismatch {
                            span: expr.span(),
                            expected: expected.clone(),
                            actual: inferred.clone(),
                        });
                    }
                    self.ctx.bind(&name_str, expected.clone());
                } else {
                    self.ctx.bind(&name_str, inferred);
                }
            }
            DefineValue::Function {
                params,
                ret_ty,
                body,
            } => {
                self.ctx.push_scope();
                let param_tys: Vec<Ty> = params
                    .iter()
                    .map(|p| {
                        self.ctx
                            .bind(self.resolve(&p.name).to_string(), p.ty.clone());
                        p.ty.clone()
                    })
                    .collect();
                if let Some(rt) = ret_ty {
                    if *rt != Ty::Error {
                        self.check(body, rt);
                    }
                } else {
                    let _ = self.synth(body);
                }
                self.ctx.pop_scope();

                let fn_ret = ret_ty.clone().unwrap_or(Ty::Error);
                let fn_ty = Ty::Fun {
                    params: param_tys,
                    ret: Box::new(fn_ret),
                };
                if let Some(expected) = declared_ty {
                    if *expected != Ty::Error && fn_ty != Ty::Error && fn_ty != *expected {
                        self.err(TypeError::Mismatch {
                            span: _span,
                            expected: expected.clone(),
                            actual: fn_ty.clone(),
                        });
                    }
                    self.ctx.bind(&name_str, expected.clone());
                } else {
                    self.ctx.bind(&name_str, fn_ty);
                }
            }
        }
    }

    // Synthesis: synth(Γ, e) ⇒ T

    pub fn synth(&mut self, expr: &Expr) -> Ty {
        match expr {
            Expr::Int { .. } => Ty::Int,
            Expr::Float { .. } => Ty::Float,
            Expr::Str { .. } => Ty::Str,
            Expr::Quote { .. } => Ty::Quoted,

            Expr::Symbol { name, span } => {
                let s = self.resolve(name).to_string();
                match self.ctx.lookup(&s) {
                    Some(ty) => ty.clone(),
                    None => {
                        self.err(TypeError::Unbound {
                            span: *span,
                            name: s,
                        });
                        Ty::Error
                    }
                }
            }

            Expr::Ascription { expr, ty, .. } => {
                if *ty == Ty::Error {
                    return Ty::Error;
                }
                self.check(expr, ty);
                ty.clone()
            }

            Expr::If {
                cond,
                then_branch,
                else_branch,
                span: _,
            } => {
                self.check(cond, &Ty::Bool);
                let then_ty = self.synth(then_branch);
                let else_ty = self.synth(else_branch);
                if then_ty == Ty::Error || else_ty == Ty::Error {
                    return Ty::Error;
                }
                if then_ty != else_ty {
                    self.err(TypeError::Mismatch {
                        span: else_branch.span(),
                        expected: then_ty.clone(),
                        actual: else_ty,
                    });
                }
                then_ty
            }

            Expr::Let { bindings, body, .. } => {
                self.ctx.push_scope();
                for b in bindings {
                    if b.ty != Ty::Error {
                        self.check(&b.init, &b.ty);
                        self.ctx
                            .bind(self.resolve(&b.name).to_string(), b.ty.clone());
                    }
                }
                let body_ty = self.synth(body);
                self.ctx.pop_scope();
                body_ty
            }

            Expr::Lambda {
                params,
                ret_ty,
                body,
                ..
            } => {
                self.ctx.push_scope();
                let param_tys: Vec<Ty> = params
                    .iter()
                    .map(|p| {
                        self.ctx
                            .bind(self.resolve(&p.name).to_string(), p.ty.clone());
                        p.ty.clone()
                    })
                    .collect();
                if *ret_ty != Ty::Error {
                    self.check(body, ret_ty);
                }
                self.ctx.pop_scope();
                Ty::Fun {
                    params: param_tys,
                    ret: Box::new(ret_ty.clone()),
                }
            }

            Expr::Apply { head, args, span } => {
                let head_ty = self.synth(head);
                if head_ty == Ty::Error {
                    return Ty::Error;
                }
                match head_ty {
                    Ty::Fun { params, ret } => {
                        if args.len() != params.len() {
                            self.err(TypeError::ArityMismatch {
                                span: *span,
                                expected: params.len(),
                                actual: args.len(),
                            });
                            return Ty::Error;
                        }
                        for (arg, expected) in args.iter().zip(params.iter()) {
                            self.check(arg, expected);
                        }
                        *ret
                    }
                    other => {
                        self.err(TypeError::NotAFunction {
                            span: head.span(),
                            actual: other,
                        });
                        Ty::Error
                    }
                }
            }

            Expr::Error(_) => Ty::Error,
        }
    }

    // Checking: check(Γ, e, T)

    pub fn check(&mut self, expr: &Expr, expected: &Ty) {
        if *expected == Ty::Error {
            return;
        }
        let actual = self.synth(expr);
        if actual == Ty::Error {
            return;
        }
        if actual != *expected {
            self.err(TypeError::Mismatch {
                span: expr.span(),
                expected: expected.clone(),
                actual,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lex::Lexer;
    use crate::{lower, parse};

    /// Full pipeline: lex → parse → lower → check.
    fn check_src(src: &str) -> Vec<TypeError> {
        let lexer = Lexer::new(src);
        let (tokens, lex_errs, rodeo) = lexer.tokenise();
        assert!(lex_errs.is_empty(), "lex errors: {lex_errs:?}");
        let (cst, parse_errs) = parse::parse(tokens);
        assert!(parse_errs.is_empty(), "parse errors: {parse_errs:?}");
        let (ast, lower_errs) = lower::lower(&cst, &rodeo);
        assert!(lower_errs.is_empty(), "lower errors: {lower_errs:?}");
        let (_, type_errs) = check_document(&ast, &rodeo, Ctx::with_builtins());
        type_errs
    }

    fn check_src_with(src: &str, bindings: Vec<(&str, Ty)>) -> Vec<TypeError> {
        let lexer = Lexer::new(src);
        let (tokens, lex_errs, rodeo) = lexer.tokenise();
        assert!(lex_errs.is_empty());
        let (cst, parse_errs) = parse::parse(tokens);
        assert!(parse_errs.is_empty());
        let (ast, lower_errs) = lower::lower(&cst, &rodeo);
        assert!(lower_errs.is_empty());
        let mut ctx = Ctx::with_builtins();
        for (name, ty) in bindings {
            ctx.bind(name, ty);
        }
        let (_, type_errs) = check_document(&ast, &rodeo, ctx);
        type_errs
    }

    #[test]
    fn literal_int_ok() {
        assert!(check_src("\\(: 42 Int)").is_empty());
    }

    #[test]
    fn literal_str_ok() {
        assert!(check_src("\\(: \"hello\" Str)").is_empty());
    }

    #[test]
    fn literal_float_ok() {
        assert!(check_src("\\(: 3.14 Float)").is_empty());
    }

    #[test]
    fn literal_mismatch() {
        let errs = check_src("\\(: 42 Str)");
        assert_eq!(errs.len(), 1);
        assert!(matches!(errs[0], TypeError::Mismatch { .. }));
    }

    #[test]
    fn ascription_propagates() {
        assert!(check_src("\\(: (+ 1 2) Int)").is_empty());
    }

    #[test]
    fn ascription_wrong_type() {
        let errs = check_src("\\(: (+ 1 2) Str)");
        assert_eq!(errs.len(), 1);
    }

    #[test]
    fn builtin_add() {
        assert!(check_src("\\(+ 1 2)").is_empty());
    }

    #[test]
    fn builtin_concat() {
        assert!(check_src("\\(concat \"a\" \"b\")").is_empty());
    }

    #[test]
    fn builtin_wrong_arg_type() {
        let errs = check_src("\\(+ 1 \"nope\")");
        assert_eq!(errs.len(), 1);
    }

    #[test]
    fn builtin_wrong_arity() {
        let errs = check_src("\\(+ 1)");
        assert_eq!(errs.len(), 1);
        assert!(matches!(errs[0], TypeError::ArityMismatch { .. }));
    }

    #[test]
    fn apply_non_function() {
        let errs = check_src("\\(: (42 1) Int)");
        assert!(
            errs.iter()
                .any(|e| matches!(e, TypeError::NotAFunction { .. }))
        );
    }

    #[test]
    fn unbound_variable() {
        let errs = check_src("\\(foo 1)");
        assert!(errs.iter().any(|e| matches!(e, TypeError::Unbound { .. })));
    }

    #[test]
    fn if_ok() {
        assert!(check_src_with("\\(if true 1 2)", vec![("true", Ty::Bool)]).is_empty());
    }

    #[test]
    fn if_cond_not_bool() {
        let errs = check_src("\\(if 1 2 3)");
        assert!(errs.iter().any(|e| matches!(e, TypeError::Mismatch { .. })));
    }

    #[test]
    fn if_branches_disagree() {
        let errs = check_src_with("\\(if true 1 \"nope\")", vec![("true", Ty::Bool)]);
        assert!(errs.iter().any(|e| matches!(e, TypeError::Mismatch { .. })));
    }

    #[test]
    fn let_binding_ok() {
        assert!(check_src("\\(let ((x Int 1)) (+ x 2))").is_empty());
    }

    #[test]
    fn let_binding_type_error() {
        let errs = check_src("\\(let ((x Int \"nope\")) x)");
        assert!(errs.iter().any(|e| matches!(e, TypeError::Mismatch { .. })));
    }

    #[test]
    fn let_body_uses_binding() {
        assert!(check_src("\\(: (let ((s Str \"hi\")) (concat s s)) Str)").is_empty());
    }

    #[test]
    fn lambda_identity() {
        assert!(check_src("\\(: (lambda ((x Int)) Int x) (-> Int Int))").is_empty());
    }

    #[test]
    fn lambda_body_mismatch() {
        let errs = check_src("\\(lambda ((x Int)) Int \"nope\")");
        assert!(errs.iter().any(|e| matches!(e, TypeError::Mismatch { .. })));
    }

    #[test]
    fn lambda_with_colon_syntax() {
        assert!(check_src("\\(: (lambda ((x Int)) : Int (+ x 1)) (-> Int Int))").is_empty());
    }

    #[test]
    fn quoted_is_quoted_type() {
        assert!(check_src("\\(: '(a b c) Quoted)").is_empty());
    }

    #[test]
    fn nested_application() {
        assert!(check_src("\\(+ (+ 1 2) (* 3 4))").is_empty());
    }

    #[test]
    fn directives_and_text_ok() {
        assert!(check_src("\\title Hello\n\\date 2026\n\nSome text.\n").is_empty());
    }

    #[test]
    fn user_binding() {
        let errs = check_src_with(
            "\\(: (double 5) Int)",
            vec![(
                "double",
                Ty::Fun {
                    params: vec![Ty::Int],
                    ret: Box::new(Ty::Int),
                },
            )],
        );
        assert!(errs.is_empty());
    }

    #[test]
    fn error_type_suppresses_cascade() {
        let errs = check_src("\\(+ bogus 1)");
        assert!(errs.iter().any(|e| matches!(e, TypeError::Unbound { .. })));
        assert!(errs.len() <= 2);
    }

    #[test]
    fn define_simple_value() {
        let errs = check_src("\\(define x 42)\n\\(: (+ x 1) Int)");
        assert!(errs.is_empty(), "{errs:?}");
    }

    #[test]
    fn define_with_annotation() {
        let errs = check_src(
            "\\(: greeting Str)\n\\(define greeting \"hello\")\n\\(: (concat greeting \" world\") Str)",
        );
        assert!(errs.is_empty(), "{errs:?}");
    }

    #[test]
    fn define_annotation_mismatch() {
        let errs = check_src("\\(: x Str)\n\\(define x 42)");
        assert!(errs.iter().any(|e| matches!(e, TypeError::Mismatch { .. })));
    }

    #[test]
    fn define_function_typed() {
        let errs = check_src("\\(define add ((x Int) (y Int)) : Int (+ x y))\n\\(: (add 1 2) Int)");
        assert!(errs.is_empty(), "{errs:?}");
    }

    #[test]
    fn use_item_is_accepted() {
        // `use` items are accepted without error (resolution is a separate pass).
        let errs = check_src("\\(use \"some/path\")");
        assert!(errs.is_empty());
    }
}
