// Concrete syntax tree — the raw shape produced by the parser.
//
// Every node maps directly to tokens without interpreting special forms,
// types, or other semantic structure.  A later lowering pass converts
// the CST into the typed AST.

use lasso::Spur;

use crate::lex::Span;

/// A complete Tendril document.
#[derive(Debug)]
pub struct Document {
    pub items: Vec<Item>,
}

/// A top-level document item.
#[derive(Debug)]
pub enum Item {
    /// `\key value` directive.
    Directive { key: Spur, value: Spur, span: Span },
    /// Plain-text paragraph.
    Text { text: Spur, span: Span },
    /// An embedded expression opened by `\(...)`.
    Expr(Expr),
    /// Placeholder produced during error recovery.
    Error(Span),
}
impl Item {
    pub fn span(&self) -> Span {
        match self {
            Item::Directive { span, .. } | Item::Text { span, .. } | Item::Error(span) => *span,
            Item::Expr(expr) => expr.span(),
        }
    }
}
/// A node in the Lisp-style expression sub-language.
#[derive(Debug)]
pub enum Expr {
    /// `(head args…)` — a parenthesised list.
    List { elements: Vec<Expr>, span: Span },
    /// An identifier / symbol.
    Symbol { name: Spur, span: Span },
    /// A double-quoted string literal.
    Str { value: Spur, span: Span },
    /// An integer literal.
    Int { value: i64, span: Span },
    /// A floating-point literal.
    Float { value: f64, span: Span },
    /// `'expr` — quote shorthand.
    Quote { inner: Box<Expr>, span: Span },
    /// Placeholder produced during error recovery.
    Error(Span),
}

impl Expr {
    pub fn span(&self) -> Span {
        match self {
            Expr::List { span, .. }
            | Expr::Symbol { span, .. }
            | Expr::Str { span, .. }
            | Expr::Int { span, .. }
            | Expr::Float { span, .. }
            | Expr::Quote { span, .. }
            | Expr::Error(span) => *span,
        }
    }
}
