// Typed abstract syntax tree.
//
// Produced by lowering the CST.  Special forms (let, lambda, if, ascription)
// are recognised and desugared; type annotations are parsed into `Ty` nodes.

use lasso::Spur;

use crate::lex::Span;

/// Concrete type representation — no unification variables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ty {
    Int,
    Float,
    Str,
    Bool,
    Symbol,
    /// `(List T)`
    List(Box<Ty>),
    /// `(-> P₁ P₂ … R)`
    Fun {
        params: Vec<Ty>,
        ret: Box<Ty>,
    },
    Named(String),
    /// Type of `'(…)` / `'sym`.
    Quoted,
    /// DOM node produced by document-aware builtins.
    Node,
    /// Poison type injected after an error.
    Error,
}

impl std::fmt::Display for Ty {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Ty::Int => write!(f, "Int"),
            Ty::Float => write!(f, "Float"),
            Ty::Str => write!(f, "Str"),
            Ty::Bool => write!(f, "Bool"),
            Ty::Symbol => write!(f, "Symbol"),
            Ty::List(inner) => write!(f, "(List {inner})"),
            Ty::Fun { params, ret } => {
                write!(f, "(-> ")?;
                for p in params {
                    write!(f, "{p} ")?;
                }
                write!(f, "{ret})")
            }
            Ty::Named(n) => write!(f, "{n}"),
            Ty::Quoted => write!(f, "Quoted"),
            Ty::Node => write!(f, "Node"),
            Ty::Error => write!(f, "<error>"),
        }
    }
}

/// A typed document — sequence of top-level items.
#[derive(Debug)]
pub struct Document {
    pub items: Vec<Item>,
}

#[derive(Debug)]
pub enum Item {
    Directive {
        key: Spur,
        value: Spur,
        span: Span,
    },
    Text {
        text: Spur,
        span: Span,
    },
    Expr(Expr),
    /// `(use "path")` — import definitions from another Tendril file.
    Use {
        path: String,
        span: Span,
    },
    /// `(define name expr)` or `(define name (params…) body)` — top-level binding.
    Define {
        name: Spur,
        ty: Option<Ty>,
        value: DefineValue,
        span: Span,
    },
    Error(Span),
}

/// The right-hand side of a `define` form.
#[derive(Debug)]
pub enum DefineValue {
    /// `(define name expr)` — a simple value binding.
    Expr(Expr),
    /// `(define name (params…) body)` — a function definition.
    Function {
        params: Vec<Param>,
        ret_ty: Option<Ty>,
        body: Expr,
    },
}

/// Typed expression — special forms are first-class variants.
#[derive(Debug)]
pub enum Expr {
    /// `(: expr Ty)` — type ascription.
    Ascription {
        expr: Box<Expr>,
        ty: Ty,
        span: Span,
    },
    /// `(if cond then else)`
    If {
        cond: Box<Expr>,
        then_branch: Box<Expr>,
        else_branch: Box<Expr>,
        span: Span,
    },
    /// `(let ((name Ty init) …) body)`
    Let {
        bindings: Vec<Binding>,
        body: Box<Expr>,
        span: Span,
    },
    /// `(lambda ((name Ty) …) ret_ty body)`
    Lambda {
        params: Vec<Param>,
        ret_ty: Ty,
        body: Box<Expr>,
        span: Span,
    },
    /// `(head args…)` — function application.
    Apply {
        head: Box<Expr>,
        args: Vec<Expr>,
        span: Span,
    },
    Symbol {
        name: Spur,
        span: Span,
    },
    Str {
        value: Spur,
        span: Span,
    },
    Int {
        value: i64,
        span: Span,
    },
    Float {
        value: f64,
        span: Span,
    },
    Quote {
        inner: Box<Expr>,
        span: Span,
    },
    Error(Span),
}

#[derive(Debug)]
pub struct Binding {
    pub name: Spur,
    pub ty: Ty,
    pub init: Expr,
    pub span: Span,
}

#[derive(Debug)]
pub struct Param {
    pub name: Spur,
    pub ty: Ty,
    pub span: Span,
}

impl Expr {
    pub fn span(&self) -> Span {
        match self {
            Expr::Ascription { span, .. }
            | Expr::If { span, .. }
            | Expr::Let { span, .. }
            | Expr::Lambda { span, .. }
            | Expr::Apply { span, .. }
            | Expr::Symbol { span, .. }
            | Expr::Str { span, .. }
            | Expr::Int { span, .. }
            | Expr::Float { span, .. }
            | Expr::Quote { span, .. }
            | Expr::Error(span) => *span,
        }
    }
}
