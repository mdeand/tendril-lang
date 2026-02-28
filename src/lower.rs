// CST → AST lowering.
//
// Walks the untyped CST produced by the parser and builds the typed AST.
// Special forms (`:`, `if`, `let`, `lambda`, `define`, `use`) are recognised
// and desugared into first-class AST variants; type annotations are parsed
// into `Ty`.  Forward type annotations `(: name Ty)` are fused with the
// corresponding `define`.

use std::collections::{HashMap, HashSet};

use lasso::{Rodeo, Spur};

use crate::ast::{self, Binding, Param, Ty};
use crate::cst;
use crate::lex::Span;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LowerError {
    InvalidType { span: Span, message: String },
    BadForm { span: Span, message: String },
}

impl std::fmt::Display for LowerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LowerError::InvalidType { span, message } => {
                write!(f, "byte {}: {message}", span.start)
            }
            LowerError::BadForm { span, message } => {
                write!(f, "byte {}: {message}", span.start)
            }
        }
    }
}

pub struct Lower<'r> {
    rodeo: &'r Rodeo,
    pub errors: Vec<LowerError>,
}

pub fn lower(doc: &cst::Document, rodeo: &Rodeo) -> (ast::Document, Vec<LowerError>) {
    let mut l = Lower {
        rodeo,
        errors: Vec::new(),
    };
    let ast_doc = l.lower_document(doc);
    (ast_doc, l.errors)
}

impl<'r> Lower<'r> {
    fn resolve(&self, spur: &Spur) -> &str {
        self.rodeo.resolve(spur)
    }

    fn err(&mut self, e: LowerError) {
        self.errors.push(e);
    }

    // Document

    fn lower_document(&mut self, doc: &cst::Document) -> ast::Document {
        // First pass: collect forward type annotations.
        // `(: name Ty)` at the top level annotates the *next* `define` of
        // the same name.  We scan the CST items to build a map of
        // name → Ty, consuming these annotation items.
        let mut annotations: HashMap<String, Ty> = HashMap::new();
        let mut skip: HashSet<usize> = HashSet::new();

        for (i, item) in doc.items.iter().enumerate() {
            if let cst::Item::Expr(cst::Expr::List { elements, .. }) = item
                && elements.len() == 3
                && self.is_head(elements, ":")
                && let cst::Expr::Symbol { name, .. } = &elements[1]
            {
                let sym = self.resolve(name).to_string();
                let ty = self.parse_type(&elements[2]);
                annotations.insert(sym, ty);
                skip.insert(i);
            }
        }

        // Second pass: lower items, attaching annotations to defines.
        let mut items = Vec::new();
        for (i, cst_item) in doc.items.iter().enumerate() {
            if skip.contains(&i) {
                continue;
            }
            let mut item = self.lower_item(cst_item);
            // Attach a pending annotation if this is a matching define.
            if let ast::Item::Define {
                ref name,
                ref mut ty,
                ..
            } = item
            {
                let name_str = self.resolve(name).to_string();
                if let Some(ann_ty) = annotations.remove(&name_str) {
                    *ty = Some(ann_ty);
                }
            }
            items.push(item);
        }

        ast::Document { items }
    }

    fn lower_item(&mut self, item: &cst::Item) -> ast::Item {
        match item {
            cst::Item::Directive { key, value, span } => ast::Item::Directive {
                key: *key,
                value: *value,
                span: *span,
            },
            cst::Item::Text { text, span } => ast::Item::Text {
                text: *text,
                span: *span,
            },
            cst::Item::Expr(cst::Expr::List { elements, span })
                if self.is_head(elements, "define") =>
            {
                self.lower_define(elements, *span)
            }
            cst::Item::Expr(cst::Expr::List { elements, span })
                if self.is_head(elements, "use") =>
            {
                self.lower_use(elements, *span)
            }
            cst::Item::Expr(expr) => ast::Item::Expr(self.lower_expr(expr)),
            cst::Item::Error(span) => ast::Item::Error(*span),
        }
    }

    /// Check whether a list's head symbol matches a keyword.
    fn is_head(&self, elements: &[cst::Expr], keyword: &str) -> bool {
        if let Some(cst::Expr::Symbol { name, .. }) = elements.first() {
            self.resolve(name) == keyword
        } else {
            false
        }
    }

    // Expressions

    fn lower_expr(&mut self, expr: &cst::Expr) -> ast::Expr {
        match expr {
            cst::Expr::Symbol { name, span } => ast::Expr::Symbol {
                name: *name,
                span: *span,
            },
            cst::Expr::Str { value, span } => ast::Expr::Str {
                value: *value,
                span: *span,
            },
            cst::Expr::Int { value, span } => ast::Expr::Int {
                value: *value,
                span: *span,
            },
            cst::Expr::Float { value, span } => ast::Expr::Float {
                value: *value,
                span: *span,
            },
            cst::Expr::Quote { inner, span } => ast::Expr::Quote {
                inner: Box::new(self.lower_expr(inner)),
                span: *span,
            },
            cst::Expr::List { elements, span } => self.lower_list(elements, *span),
            cst::Expr::Error(span) => ast::Expr::Error(*span),
        }
    }

    fn lower_list(&mut self, elements: &[cst::Expr], span: Span) -> ast::Expr {
        if elements.is_empty() {
            return ast::Expr::Apply {
                head: Box::new(ast::Expr::Error(span)),
                args: vec![],
                span,
            };
        }

        if let cst::Expr::Symbol { name, .. } = &elements[0] {
            let head = self.resolve(name).to_string();
            match head.as_str() {
                ":" => return self.lower_ascription(elements, span),
                "if" => return self.lower_if(elements, span),
                "let" => return self.lower_let(elements, span),
                "lambda" | "λ" => return self.lower_lambda(elements, span),
                _ => {}
            }
        }

        // General application.
        let head = self.lower_expr(&elements[0]);
        let args = elements[1..].iter().map(|e| self.lower_expr(e)).collect();
        ast::Expr::Apply {
            head: Box::new(head),
            args,
            span,
        }
    }

    // Special forms

    fn lower_ascription(&mut self, elements: &[cst::Expr], span: Span) -> ast::Expr {
        if elements.len() != 3 {
            self.err(LowerError::BadForm {
                span,
                message: "(: expr Type) requires exactly 2 arguments".into(),
            });
            return ast::Expr::Error(span);
        }
        let ty = self.parse_type(&elements[2]);
        let expr = self.lower_expr(&elements[1]);
        ast::Expr::Ascription {
            expr: Box::new(expr),
            ty,
            span,
        }
    }

    fn lower_if(&mut self, elements: &[cst::Expr], span: Span) -> ast::Expr {
        if elements.len() != 4 {
            self.err(LowerError::BadForm {
                span,
                message: "(if cond then else) requires exactly 3 arguments".into(),
            });
            return ast::Expr::Error(span);
        }
        ast::Expr::If {
            cond: Box::new(self.lower_expr(&elements[1])),
            then_branch: Box::new(self.lower_expr(&elements[2])),
            else_branch: Box::new(self.lower_expr(&elements[3])),
            span,
        }
    }

    fn lower_let(&mut self, elements: &[cst::Expr], span: Span) -> ast::Expr {
        if elements.len() != 3 {
            self.err(LowerError::BadForm {
                span,
                message: "(let bindings body) requires exactly 2 arguments".into(),
            });
            return ast::Expr::Error(span);
        }
        let raw_bindings = match &elements[1] {
            cst::Expr::List { elements, .. } => elements,
            other => {
                self.err(LowerError::BadForm {
                    span: other.span(),
                    message: "expected binding list".into(),
                });
                return ast::Expr::Error(span);
            }
        };

        let mut bindings = Vec::new();
        for b in raw_bindings {
            match b {
                cst::Expr::List {
                    elements: parts,
                    span: bspan,
                } if parts.len() == 3 => {
                    let name = match &parts[0] {
                        cst::Expr::Symbol { name, .. } => *name,
                        other => {
                            self.err(LowerError::BadForm {
                                span: other.span(),
                                message: "expected identifier in let binding".into(),
                            });
                            continue;
                        }
                    };
                    let ty = self.parse_type(&parts[1]);
                    let init = self.lower_expr(&parts[2]);
                    bindings.push(Binding {
                        name,
                        ty,
                        init,
                        span: *bspan,
                    });
                }
                other => {
                    self.err(LowerError::BadForm {
                        span: other.span(),
                        message: "let binding must be (name Type expr)".into(),
                    });
                }
            }
        }

        let body = self.lower_expr(&elements[2]);
        ast::Expr::Let {
            bindings,
            body: Box::new(body),
            span,
        }
    }

    fn lower_lambda(&mut self, elements: &[cst::Expr], span: Span) -> ast::Expr {
        // (lambda ((x T) …) RetTy body)         — 4 elements
        // (lambda ((x T) …) : RetTy body)       — 5 elements
        let (params_expr, ret_expr, body_expr) = if elements.len() == 5 {
            // Expect `:` as element[2].
            if let cst::Expr::Symbol { name, .. } = &elements[2]
                && self.resolve(name) != ":"
            {
                self.err(LowerError::BadForm {
                    span: elements[2].span(),
                    message: "expected ':' before return type".into(),
                });
                return ast::Expr::Error(span);
            }
            (&elements[1], &elements[3], &elements[4])
        } else if elements.len() == 4 {
            (&elements[1], &elements[2], &elements[3])
        } else {
            self.err(LowerError::BadForm {
                span,
                message: "lambda requires (params RetTy body)".into(),
            });
            return ast::Expr::Error(span);
        };

        let raw_params = match params_expr {
            cst::Expr::List { elements, .. } => elements,
            other => {
                self.err(LowerError::BadForm {
                    span: other.span(),
                    message: "expected parameter list".into(),
                });
                return ast::Expr::Error(span);
            }
        };

        let mut params = Vec::new();
        for p in raw_params {
            match p {
                cst::Expr::List {
                    elements: parts,
                    span: pspan,
                } if parts.len() == 2 => {
                    let name = match &parts[0] {
                        cst::Expr::Symbol { name, .. } => *name,
                        other => {
                            self.err(LowerError::BadForm {
                                span: other.span(),
                                message: "expected parameter name".into(),
                            });
                            continue;
                        }
                    };
                    let ty = self.parse_type(&parts[1]);
                    params.push(Param {
                        name,
                        ty,
                        span: *pspan,
                    });
                }
                other => {
                    self.err(LowerError::BadForm {
                        span: other.span(),
                        message: "parameter must be (name Type)".into(),
                    });
                }
            }
        }

        let ret_ty = self.parse_type(ret_expr);
        let body = self.lower_expr(body_expr);
        ast::Expr::Lambda {
            params,
            ret_ty,
            body: Box::new(body),
            span,
        }
    }

    // ── Top-level define / use ────────────────────────────────────────────

    /// Lower `(define name expr)` or `(define name (params…) body)`.
    fn lower_define(&mut self, elements: &[cst::Expr], span: Span) -> ast::Item {
        // Minimum: (define name value) → 3 elements
        if elements.len() < 3 {
            self.err(LowerError::BadForm {
                span,
                message: "(define name expr) requires at least 2 arguments".into(),
            });
            return ast::Item::Error(span);
        }

        let name = match &elements[1] {
            cst::Expr::Symbol { name, .. } => *name,
            other => {
                self.err(LowerError::BadForm {
                    span: other.span(),
                    message: "expected identifier after define".into(),
                });
                return ast::Item::Error(span);
            }
        };

        // Detect function form: (define name (params…) body)
        // where element[2] is a list of parameters (each a bare symbol).
        if elements.len() >= 4
            && let cst::Expr::List {
                elements: param_elems,
                ..
            } = &elements[2]
            && self.looks_like_param_list(param_elems)
        {
            return self.lower_define_function(name, param_elems, &elements[3..], span);
        }

        // Simple value form: (define name expr)
        if elements.len() != 3 {
            self.err(LowerError::BadForm {
                span,
                message: "(define name expr) — too many arguments".into(),
            });
            return ast::Item::Error(span);
        }
        let value = self.lower_expr(&elements[2]);
        ast::Item::Define {
            name,
            ty: None,
            value: ast::DefineValue::Expr(value),
            span,
        }
    }

    /// Heuristic: a param list is a flat list of symbols (possibly paired
    /// with types).  We check that every element is either a symbol or a
    /// two-element list `(name Type)`.
    fn looks_like_param_list(&self, elems: &[cst::Expr]) -> bool {
        elems.iter().all(|e| {
            matches!(e, cst::Expr::Symbol { .. })
                || matches!(e, cst::Expr::List { elements, .. } if elements.len() == 2)
        })
    }

    fn lower_define_function(
        &mut self,
        name: Spur,
        param_elems: &[cst::Expr],
        rest: &[cst::Expr],
        span: Span,
    ) -> ast::Item {
        let mut params = Vec::new();
        for p in param_elems {
            match p {
                // Typed parameter: (x Int)
                cst::Expr::List {
                    elements: parts,
                    span: pspan,
                } if parts.len() == 2 => {
                    let pname = match &parts[0] {
                        cst::Expr::Symbol { name, .. } => *name,
                        other => {
                            self.err(LowerError::BadForm {
                                span: other.span(),
                                message: "expected parameter name".into(),
                            });
                            continue;
                        }
                    };
                    let ty = self.parse_type(&parts[1]);
                    params.push(Param {
                        name: pname,
                        ty,
                        span: *pspan,
                    });
                }
                // Bare symbol (untyped — will need annotation or inference later).
                cst::Expr::Symbol {
                    name: pname,
                    span: pspan,
                } => {
                    params.push(Param {
                        name: *pname,
                        ty: Ty::Error, // placeholder
                        span: *pspan,
                    });
                }
                other => {
                    self.err(LowerError::BadForm {
                        span: other.span(),
                        message: "invalid parameter form".into(),
                    });
                }
            }
        }

        // Optional return type annotation via `: RetTy` before body.
        let (ret_ty, body_expr) = if rest.len() == 3 {
            // (define name (params) : RetTy body)
            if let cst::Expr::Symbol { name, .. } = &rest[0] {
                if self.resolve(name) == ":" {
                    let rt = self.parse_type(&rest[1]);
                    (Some(rt), &rest[2])
                } else {
                    self.err(LowerError::BadForm {
                        span,
                        message: "define function: expected `: RetTy body`".into(),
                    });
                    return ast::Item::Error(span);
                }
            } else {
                self.err(LowerError::BadForm {
                    span,
                    message: "define function: too many arguments".into(),
                });
                return ast::Item::Error(span);
            }
        } else if rest.len() == 1 {
            (None, &rest[0])
        } else {
            self.err(LowerError::BadForm {
                span,
                message: "define function: expected body expression".into(),
            });
            return ast::Item::Error(span);
        };

        let body = self.lower_expr(body_expr);
        ast::Item::Define {
            name,
            ty: None,
            value: ast::DefineValue::Function {
                params,
                ret_ty,
                body,
            },
            span,
        }
    }

    /// Lower `(use "path")`.
    fn lower_use(&mut self, elements: &[cst::Expr], span: Span) -> ast::Item {
        if elements.len() != 2 {
            self.err(LowerError::BadForm {
                span,
                message: "(use \"path\") requires exactly 1 argument".into(),
            });
            return ast::Item::Error(span);
        }
        match &elements[1] {
            cst::Expr::Str { value, .. } => {
                let path = self.resolve(value).to_string();
                ast::Item::Use { path, span }
            }
            other => {
                self.err(LowerError::BadForm {
                    span: other.span(),
                    message: "use path must be a string literal".into(),
                });
                ast::Item::Error(span)
            }
        }
    }

    // Type expression parser

    fn parse_type(&mut self, expr: &cst::Expr) -> Ty {
        match expr {
            cst::Expr::Symbol { name, .. } => {
                let s = self.resolve(name);
                match s {
                    "Int" => Ty::Int,
                    "Float" => Ty::Float,
                    "Str" => Ty::Str,
                    "Bool" => Ty::Bool,
                    "Symbol" => Ty::Symbol,
                    "Quoted" => Ty::Quoted,
                    "Node" => Ty::Node,
                    other => Ty::Named(other.to_string()),
                }
            }
            cst::Expr::List { elements, span } => self.parse_type_list(elements, *span),
            other => {
                self.err(LowerError::InvalidType {
                    span: other.span(),
                    message: "expected a type expression".into(),
                });
                Ty::Error
            }
        }
    }

    fn parse_type_list(&mut self, elements: &[cst::Expr], span: Span) -> Ty {
        if elements.is_empty() {
            self.err(LowerError::InvalidType {
                span,
                message: "empty type expression".into(),
            });
            return Ty::Error;
        }
        let head = match &elements[0] {
            cst::Expr::Symbol { name, .. } => self.resolve(name).to_string(),
            other => {
                self.err(LowerError::InvalidType {
                    span: other.span(),
                    message: "expected type constructor name".into(),
                });
                return Ty::Error;
            }
        };
        match head.as_str() {
            "List" => {
                if elements.len() != 2 {
                    self.err(LowerError::InvalidType {
                        span,
                        message: "List takes exactly one type argument".into(),
                    });
                    return Ty::Error;
                }
                Ty::List(Box::new(self.parse_type(&elements[1])))
            }
            "->" => {
                if elements.len() < 2 {
                    self.err(LowerError::InvalidType {
                        span,
                        message: "-> requires at least a return type".into(),
                    });
                    return Ty::Error;
                }
                let params: Vec<Ty> = elements[1..elements.len() - 1]
                    .iter()
                    .map(|e| self.parse_type(e))
                    .collect();
                let ret = self.parse_type(elements.last().unwrap());
                Ty::Fun {
                    params,
                    ret: Box::new(ret),
                }
            }
            _ => {
                self.err(LowerError::InvalidType {
                    span,
                    message: format!("unknown type constructor '{head}'"),
                });
                Ty::Error
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lex::Lexer;
    use crate::parse;

    fn lower_src(src: &str) -> (ast::Document, Vec<LowerError>, Rodeo) {
        let lexer = Lexer::new(src);
        let (tokens, lex_errs, rodeo) = lexer.tokenise();
        assert!(lex_errs.is_empty(), "lex errors: {lex_errs:?}");
        let (cst_doc, parse_errs) = parse::parse(tokens);
        assert!(parse_errs.is_empty(), "parse errors: {parse_errs:?}");
        let (ast_doc, lower_errs) = lower(&cst_doc, &rodeo);
        (ast_doc, lower_errs, rodeo)
    }

    #[test]
    fn ascription_lowered() {
        let (doc, errs, _) = lower_src("\\(: 42 Int)");
        assert!(errs.is_empty(), "{errs:?}");
        assert!(matches!(
            &doc.items[0],
            ast::Item::Expr(ast::Expr::Ascription { .. })
        ));
    }

    #[test]
    fn if_lowered() {
        let (doc, errs, _) = lower_src("\\(if x 1 2)");
        assert!(errs.is_empty(), "{errs:?}");
        assert!(matches!(
            &doc.items[0],
            ast::Item::Expr(ast::Expr::If { .. })
        ));
    }

    #[test]
    fn let_lowered() {
        let (doc, errs, _) = lower_src("\\(let ((x Int 1)) x)");
        assert!(errs.is_empty(), "{errs:?}");
        match &doc.items[0] {
            ast::Item::Expr(ast::Expr::Let { bindings, .. }) => {
                assert_eq!(bindings.len(), 1);
                assert_eq!(bindings[0].ty, Ty::Int);
            }
            other => panic!("expected Let, got {other:?}"),
        }
    }

    #[test]
    fn lambda_lowered() {
        let (doc, errs, _) = lower_src("\\(lambda ((x Int)) Int x)");
        assert!(errs.is_empty(), "{errs:?}");
        match &doc.items[0] {
            ast::Item::Expr(ast::Expr::Lambda { params, ret_ty, .. }) => {
                assert_eq!(params.len(), 1);
                assert_eq!(params[0].ty, Ty::Int);
                assert_eq!(*ret_ty, Ty::Int);
            }
            other => panic!("expected Lambda, got {other:?}"),
        }
    }

    #[test]
    fn application_lowered() {
        let (doc, errs, _) = lower_src("\\(+ 1 2)");
        assert!(errs.is_empty(), "{errs:?}");
        assert!(matches!(
            &doc.items[0],
            ast::Item::Expr(ast::Expr::Apply { .. })
        ));
    }

    #[test]
    fn directives_pass_through() {
        let (doc, errs, _) = lower_src("\\title Hello\n");
        assert!(errs.is_empty());
        assert!(matches!(&doc.items[0], ast::Item::Directive { .. }));
    }

    #[test]
    fn define_simple_value() {
        let (doc, errs, _) = lower_src("\\(define x 42)");
        assert!(errs.is_empty(), "{errs:?}");
        match &doc.items[0] {
            ast::Item::Define { value, ty, .. } => {
                assert!(ty.is_none());
                assert!(matches!(
                    value,
                    ast::DefineValue::Expr(ast::Expr::Int { value: 42, .. })
                ));
            }
            other => panic!("expected Define, got {other:?}"),
        }
    }

    #[test]
    fn define_function_with_typed_params() {
        let (doc, errs, _) = lower_src("\\(define add ((x Int) (y Int)) : Int (+ x y))");
        assert!(errs.is_empty(), "{errs:?}");
        match &doc.items[0] {
            ast::Item::Define {
                value: ast::DefineValue::Function { params, ret_ty, .. },
                ..
            } => {
                assert_eq!(params.len(), 2);
                assert_eq!(params[0].ty, Ty::Int);
                assert_eq!(params[1].ty, Ty::Int);
                assert_eq!(*ret_ty, Some(Ty::Int));
            }
            other => panic!("expected Define function, got {other:?}"),
        }
    }

    #[test]
    fn define_with_forward_annotation() {
        let (doc, errs, _rodeo) = lower_src("\\(: greeting Str)\n\\(define greeting \"hello\")");
        assert!(errs.is_empty(), "{errs:?}");
        // The annotation should be fused into the define.
        assert_eq!(doc.items.len(), 1);
        match &doc.items[0] {
            ast::Item::Define { ty, .. } => {
                assert_eq!(*ty, Some(Ty::Str));
            }
            other => panic!("expected Define with annotation, got {other:?}"),
        }
    }

    #[test]
    fn use_lowered() {
        let (doc, errs, _) = lower_src("\\(use \"utils/helpers\")");
        assert!(errs.is_empty(), "{errs:?}");
        match &doc.items[0] {
            ast::Item::Use { path, .. } => {
                assert_eq!(path, "utils/helpers");
            }
            other => panic!("expected Use, got {other:?}"),
        }
    }
}
