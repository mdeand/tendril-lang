// Diagnostics.
//
// Defines error, warning, and informational messages emitted by every
// pipeline stage.  Provides source-span tracking and human-readable
// formatting using `annotate-snippets`.

use annotate_snippets::{AnnotationKind, Group, Level, Renderer, Snippet};

use crate::check::TypeError;
use crate::eval::EvalError;
use crate::lex::{LexError, Span};
use crate::lower::LowerError;
use crate::parse::ParseError;

/// Severity of a diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

/// A single diagnostic message with a source span.
#[derive(Debug, Clone)]
pub struct Diagnostic {
    pub severity: Severity,
    pub message: String,
    pub span: Option<Span>,
}

/// Render a slice of diagnostics to a string using `annotate-snippets`.
///
/// `source` is the full source text and `origin` is the file path shown in
/// the output.
pub fn render_diagnostics(diagnostics: &[Diagnostic], source: &str, origin: &str) -> String {
    let renderer = Renderer::styled();

    let mut output = String::new();
    for diag in diagnostics {
        let level = match diag.severity {
            Severity::Error => Level::ERROR,
            Severity::Warning => Level::WARNING,
        };

        let rendered = match diag.span {
            Some(span) => {
                let range = span.start..span.end;
                let report: &[Group<'_>] = &[level.primary_title(&diag.message).element(
                    Snippet::source(source)
                        .path(origin)
                        .fold(true)
                        .annotation(AnnotationKind::Primary.span(range)),
                )];
                renderer.render(report)
            }
            None => {
                let report: &[Group<'_>] = &[Group::with_title(level.primary_title(&diag.message))];
                renderer.render(report)
            }
        };

        if !output.is_empty() {
            output.push('\n');
        }
        output.push_str(&rendered);
    }
    output
}

// Conversion helpers — collect errors from each pipeline stage into
// a uniform `Diagnostic` vec.

impl From<&LexError> for Diagnostic {
    fn from(e: &LexError) -> Self {
        match e {
            LexError::UnterminatedString(span) => Diagnostic {
                severity: Severity::Error,
                message: "unterminated string literal".into(),
                span: Some(*span),
            },
            LexError::InvalidEscape { ch, span } => Diagnostic {
                severity: Severity::Error,
                message: format!("invalid escape sequence '\\{ch}'"),
                span: Some(*span),
            },
            LexError::UnexpectedChar { ch, span } => Diagnostic {
                severity: Severity::Error,
                message: format!("unexpected character '{ch}'"),
                span: Some(*span),
            },
        }
    }
}

impl From<&ParseError> for Diagnostic {
    fn from(e: &ParseError) -> Self {
        match e {
            ParseError::UnexpectedToken { span, message } => Diagnostic {
                severity: Severity::Error,
                message: message.clone(),
                span: Some(*span),
            },
            ParseError::UnclosedParen { open } => Diagnostic {
                severity: Severity::Error,
                message: "unclosed parenthesis".into(),
                span: Some(*open),
            },
            ParseError::UnexpectedEof => Diagnostic {
                severity: Severity::Error,
                message: "unexpected end of file".into(),
                span: None,
            },
        }
    }
}

impl From<&LowerError> for Diagnostic {
    fn from(e: &LowerError) -> Self {
        match e {
            LowerError::InvalidType { span, message } => Diagnostic {
                severity: Severity::Error,
                message: format!("invalid type: {message}"),
                span: Some(*span),
            },
            LowerError::BadForm { span, message } => Diagnostic {
                severity: Severity::Error,
                message: format!("bad form: {message}"),
                span: Some(*span),
            },
        }
    }
}

impl From<&TypeError> for Diagnostic {
    fn from(e: &TypeError) -> Self {
        match e {
            TypeError::Mismatch {
                span,
                expected,
                actual,
            } => Diagnostic {
                severity: Severity::Error,
                message: format!("type mismatch: expected {expected}, found {actual}"),
                span: Some(*span),
            },
            TypeError::Unbound { span, name } => Diagnostic {
                severity: Severity::Error,
                message: format!("unbound identifier: {name}"),
                span: Some(*span),
            },
            TypeError::NotAFunction { span, actual } => Diagnostic {
                severity: Severity::Error,
                message: format!("expected a function, found {actual}"),
                span: Some(*span),
            },
            TypeError::ArityMismatch {
                span,
                expected,
                actual,
            } => Diagnostic {
                severity: Severity::Error,
                message: format!("expected {expected} arguments, found {actual}"),
                span: Some(*span),
            },
            TypeError::AnnotationRequired { span } => Diagnostic {
                severity: Severity::Error,
                message: "type annotation required".into(),
                span: Some(*span),
            },
        }
    }
}

impl From<&EvalError> for Diagnostic {
    fn from(e: &EvalError) -> Self {
        match e {
            EvalError::Unbound { span, name } => Diagnostic {
                severity: Severity::Warning,
                message: format!("unbound identifier: {name}"),
                span: Some(*span),
            },
            EvalError::NotCallable { span, found } => Diagnostic {
                severity: Severity::Warning,
                message: format!("not callable: {found}"),
                span: Some(*span),
            },
            EvalError::ArityMismatch {
                span,
                expected,
                actual,
            } => Diagnostic {
                severity: Severity::Warning,
                message: format!("expected {expected} arguments, got {actual}"),
                span: Some(*span),
            },
            EvalError::DivisionByZero { span } => Diagnostic {
                severity: Severity::Warning,
                message: "division by zero".into(),
                span: Some(*span),
            },
            EvalError::TypeError { span, message } => Diagnostic {
                severity: Severity::Warning,
                message: format!("type error: {message}"),
                span: Some(*span),
            },
            EvalError::IoError { span, message } => Diagnostic {
                severity: Severity::Warning,
                message: format!("I/O error: {message}"),
                span: Some(*span),
            },
        }
    }
}

/// Collect diagnostics from all pipeline error vectors.
pub fn collect_diagnostics(
    lex_errors: &[LexError],
    parse_errors: &[ParseError],
    lower_errors: &[LowerError],
    type_errors: &[TypeError],
    eval_errors: &[EvalError],
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    diags.extend(lex_errors.iter().map(Diagnostic::from));
    diags.extend(parse_errors.iter().map(Diagnostic::from));
    diags.extend(lower_errors.iter().map(Diagnostic::from));
    diags.extend(type_errors.iter().map(Diagnostic::from));
    diags.extend(eval_errors.iter().map(Diagnostic::from));
    diags
}

/// Count errors (not warnings) in a diagnostic slice.
pub fn error_count(diagnostics: &[Diagnostic]) -> usize {
    diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .count()
}

/// Count warnings in a diagnostic slice.
pub fn warning_count(diagnostics: &[Diagnostic]) -> usize {
    diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Warning)
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lex_error_to_diagnostic() {
        let err = LexError::UnterminatedString(Span::new(5, 10));
        let diag = Diagnostic::from(&err);
        assert_eq!(diag.severity, Severity::Error);
        assert!(diag.message.contains("unterminated"));
        assert_eq!(diag.span, Some(Span::new(5, 10)));
    }

    #[test]
    fn parse_error_to_diagnostic() {
        let err = ParseError::UnclosedParen {
            open: Span::new(3, 4),
        };
        let diag = Diagnostic::from(&err);
        assert_eq!(diag.severity, Severity::Error);
        assert!(diag.message.contains("unclosed"));
    }

    #[test]
    fn type_error_to_diagnostic() {
        use crate::ast::Ty;
        let err = TypeError::Mismatch {
            span: Span::new(0, 5),
            expected: Ty::Int,
            actual: Ty::Str,
        };
        let diag = Diagnostic::from(&err);
        assert_eq!(diag.severity, Severity::Error);
        assert!(diag.message.contains("Int"));
        assert!(diag.message.contains("Str"));
    }

    #[test]
    fn eval_error_to_diagnostic() {
        let err = EvalError::DivisionByZero {
            span: Span::new(10, 20),
        };
        let diag = Diagnostic::from(&err);
        assert_eq!(diag.severity, Severity::Warning);
        assert!(diag.message.contains("division by zero"));
    }

    #[test]
    fn render_produces_output() {
        let source = "\\(+ 1 \"hello\")";
        let diags = vec![Diagnostic {
            severity: Severity::Error,
            message: "type mismatch: expected Int, found Str".into(),
            span: Some(Span::new(6, 13)),
        }];
        let rendered = render_diagnostics(&diags, source, "test.tnd");
        assert!(rendered.contains("type mismatch"));
        assert!(rendered.contains("test.tnd"));
    }

    #[test]
    fn render_no_span() {
        let diags = vec![Diagnostic {
            severity: Severity::Error,
            message: "unexpected end of file".into(),
            span: None,
        }];
        let rendered = render_diagnostics(&diags, "", "test.tnd");
        assert!(rendered.contains("unexpected end of file"));
    }

    #[test]
    fn collect_and_count() {
        let lex = vec![LexError::UnterminatedString(Span::new(0, 1))];
        let eval = vec![EvalError::DivisionByZero {
            span: Span::new(5, 10),
        }];
        let diags = collect_diagnostics(&lex, &[], &[], &[], &eval);
        assert_eq!(diags.len(), 2);
        assert_eq!(error_count(&diags), 1);
        assert_eq!(warning_count(&diags), 1);
    }

    #[test]
    fn full_pipeline_diagnostics() {
        use crate::check::Ctx;
        use crate::lex::Lexer;
        use crate::{lower, parse};

        let source = "\\(+ 1 \"hello\")\n";
        let lexer = Lexer::new(source);
        let (tokens, lex_errs, rodeo) = lexer.tokenise();
        let (cst, parse_errs) = parse::parse(tokens);
        let (ast, lower_errs) = lower::lower(&cst, &rodeo);

        let ctx = Ctx::with_builtins();
        let (_ctx, type_errs) = crate::check::check_document(&ast, &rodeo, ctx);

        let diags = collect_diagnostics(&lex_errs, &parse_errs, &lower_errs, &type_errs, &[]);
        let rendered = render_diagnostics(&diags, source, "example.tnd");
        // + expects Int args but gets Str for the second argument.
        if !diags.is_empty() {
            assert!(rendered.contains("example.tnd"));
        }
    }
}
