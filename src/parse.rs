// Recovering parser — produces a CST from the token stream.

use crate::cst::{Document, Expr, Item};
use crate::lex::{Span, Spanned, Token};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    UnexpectedToken { span: Span, message: String },
    UnclosedParen { open: Span },
    UnexpectedEof,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ParseError::UnexpectedToken { span, message } => {
                write!(f, "byte {}: {}", span.start, message)
            }
            ParseError::UnclosedParen { open } => {
                write!(f, "unclosed '(' opened at byte {}", open.start)
            }
            ParseError::UnexpectedEof => write!(f, "unexpected end of file"),
        }
    }
}

pub struct Parser {
    tokens: Vec<Spanned>,
    pos: usize,
    pub errors: Vec<ParseError>,
}

/// Convenience entry-point: parse a token stream into a document.
pub fn parse(tokens: Vec<Spanned>) -> (Document, Vec<ParseError>) {
    let mut parser = Parser::new(tokens);
    let doc = parser.parse_document();
    (doc, parser.errors)
}

impl Parser {
    pub fn new(tokens: Vec<Spanned>) -> Self {
        Self {
            tokens,
            pos: 0,
            errors: Vec::new(),
        }
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos).map(|s| &s.token)
    }

    fn span(&self) -> Span {
        self.tokens
            .get(self.pos)
            .map_or(self.eof_span(), |s| s.span)
    }

    /// A zero-width span at the end of the last token (used for EOF errors).
    fn eof_span(&self) -> Span {
        self.tokens
            .last()
            .map_or(Span::new(0, 0), |s| Span::new(s.span.end, s.span.end))
    }

    fn advance(&mut self) -> Option<&Spanned> {
        let tok = self.tokens.get(self.pos);
        if tok.is_some() {
            self.pos += 1;
        }
        tok
    }

    fn at_end(&self) -> bool {
        self.pos >= self.tokens.len()
    }

    /// Advance past the current token and return its span.  Panics if at EOF.
    fn bump(&mut self) -> Span {
        let sp = self.span();
        self.advance();
        sp
    }

    pub fn parse_document(&mut self) -> Document {
        let mut items = Vec::new();

        while !self.at_end() {
            match self.peek() {
                Some(Token::DirectiveKey(_)) => {
                    items.push(self.parse_directive());
                }
                Some(Token::Text(_)) => {
                    items.push(self.parse_text());
                }
                Some(Token::EscapeOpen) => {
                    items.push(self.parse_escape_expr());
                }
                Some(Token::RParen) => {
                    let span = self.bump();
                    self.errors.push(ParseError::UnexpectedToken {
                        span,
                        message: "stray ')' at document level".into(),
                    });
                    // Recovery: skip the token and continue.
                }
                _ => {
                    // Any other token at document level is unexpected.
                    let span = self.bump();
                    self.errors.push(ParseError::UnexpectedToken {
                        span,
                        message: "unexpected token at document level".into(),
                    });
                }
            }
        }

        Document { items }
    }

    fn parse_directive(&mut self) -> Item {
        let key_spanned = self.advance().expect("checked by caller");
        let key = match &key_spanned.token {
            Token::DirectiveKey(s) => *s,
            _ => unreachable!("caller guarantees DirectiveKey"),
        };
        let key_span = key_spanned.span;

        if let Some(Token::DirectiveValue(_)) = self.peek() {
            let val_spanned = self.advance().unwrap();
            let value = match &val_spanned.token {
                Token::DirectiveValue(s) => *s,
                _ => unreachable!(),
            };
            let span = Span::new(key_span.start, val_spanned.span.end);
            Item::Directive { key, value, span }
        } else {
            self.errors.push(ParseError::UnexpectedToken {
                span: key_span,
                message: "directive key without value".into(),
            });
            Item::Error(key_span)
        }
    }

    fn parse_text(&mut self) -> Item {
        let spanned = self.advance().expect("checked by caller");
        let text = match &spanned.token {
            Token::Text(s) => *s,
            _ => unreachable!("caller guarantees Text"),
        };
        Item::Text {
            text,
            span: spanned.span,
        }
    }

    fn parse_escape_expr(&mut self) -> Item {
        let open_span = self.bump(); // consume EscapeOpen

        let mut elements = Vec::new();
        loop {
            match self.peek() {
                Some(Token::RParen) => {
                    let close_span = self.bump();
                    let span = Span::new(open_span.start, close_span.end);
                    return Item::Expr(Expr::List { elements, span });
                }
                None => {
                    self.errors
                        .push(ParseError::UnclosedParen { open: open_span });
                    let span = Span::new(open_span.start, self.eof_span().end);
                    return Item::Expr(Expr::List { elements, span });
                }
                _ => {
                    elements.push(self.parse_expr());
                }
            }
        }
    }

    fn parse_expr(&mut self) -> Expr {
        match self.peek() {
            Some(Token::LParen) => self.parse_list(),
            Some(Token::Quote) => self.parse_quote(),
            Some(Token::Symbol(_)) => self.parse_symbol(),
            Some(Token::Str(_)) => self.parse_string(),
            Some(Token::Int(_)) => self.parse_int(),
            Some(Token::Float(_)) => self.parse_float(),
            Some(Token::RParen) => {
                let span = self.span();
                self.errors.push(ParseError::UnexpectedToken {
                    span,
                    message: "unexpected ')' in expression".into(),
                });
                Expr::Error(span)
            }
            Some(Token::EscapeOpen) => {
                let span = self.bump();
                self.errors.push(ParseError::UnexpectedToken {
                    span,
                    message: "nested '\\(' inside expression; treating as '('".into(),
                });
                self.parse_list_body(span)
            }
            Some(_) => {
                let span = self.bump();
                self.errors.push(ParseError::UnexpectedToken {
                    span,
                    message: "unexpected token in expression".into(),
                });
                Expr::Error(span)
            }
            None => {
                self.errors.push(ParseError::UnexpectedEof);
                Expr::Error(self.eof_span())
            }
        }
    }

    fn parse_symbol(&mut self) -> Expr {
        let spanned = self.advance().unwrap();
        let name = match &spanned.token {
            Token::Symbol(s) => *s,
            _ => unreachable!(),
        };
        Expr::Symbol {
            name,
            span: spanned.span,
        }
    }

    fn parse_string(&mut self) -> Expr {
        let spanned = self.advance().unwrap();
        let value = match &spanned.token {
            Token::Str(s) => *s,
            _ => unreachable!(),
        };
        Expr::Str {
            value,
            span: spanned.span,
        }
    }

    fn parse_int(&mut self) -> Expr {
        let spanned = self.advance().unwrap();
        let value = match &spanned.token {
            Token::Int(n) => *n,
            _ => unreachable!(),
        };
        Expr::Int {
            value,
            span: spanned.span,
        }
    }

    fn parse_float(&mut self) -> Expr {
        let spanned = self.advance().unwrap();
        let value = match &spanned.token {
            Token::Float(n) => *n,
            _ => unreachable!(),
        };
        Expr::Float {
            value,
            span: spanned.span,
        }
    }

    fn parse_list(&mut self) -> Expr {
        let open = self.bump(); // consume LParen
        self.parse_list_body(open)
    }

    fn parse_list_body(&mut self, open: Span) -> Expr {
        let mut elements = Vec::new();
        loop {
            match self.peek() {
                Some(Token::RParen) => {
                    let close = self.bump();
                    return Expr::List {
                        elements,
                        span: Span::new(open.start, close.end),
                    };
                }
                None => {
                    self.errors.push(ParseError::UnclosedParen { open });
                    return Expr::List {
                        elements,
                        span: Span::new(open.start, self.eof_span().end),
                    };
                }
                _ => {
                    let before = self.pos;
                    let expr = self.parse_expr();
                    // Safety valve: if parse_expr didn't advance, force-advance
                    // to prevent an infinite loop.
                    if self.pos == before {
                        let span = self.bump();
                        self.errors.push(ParseError::UnexpectedToken {
                            span,
                            message: "skipping token to recover".into(),
                        });
                        continue;
                    }
                    elements.push(expr);
                }
            }
        }
    }

    fn parse_quote(&mut self) -> Expr {
        let quote_span = self.bump(); // consume Quote token

        if self.at_end() {
            self.errors.push(ParseError::UnexpectedEof);
            return Expr::Error(quote_span);
        }

        let inner = self.parse_expr();
        let span = Span::new(quote_span.start, inner.span().end);
        Expr::Quote {
            inner: Box::new(inner),
            span,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lex::Lexer;

    fn parse_ok(src: &str) -> (Document, lasso::Rodeo) {
        let lexer = Lexer::new(src);
        let (tokens, lex_errors, rodeo) = lexer.tokenise();
        assert!(lex_errors.is_empty(), "lex errors: {lex_errors:?}");
        let (doc, parse_errors) = parse(tokens);
        assert!(parse_errors.is_empty(), "parse errors: {parse_errors:?}");
        (doc, rodeo)
    }

    fn parse_with_errors(src: &str) -> (Document, Vec<ParseError>, lasso::Rodeo) {
        let lexer = Lexer::new(src);
        let (tokens, _, rodeo) = lexer.tokenise();
        let (doc, errors) = parse(tokens);
        (doc, errors, rodeo)
    }

    #[test]
    fn empty_document() {
        let (doc, _) = parse_ok("");
        assert!(doc.items.is_empty());
    }

    #[test]
    fn directive_round_trip() {
        let (doc, rodeo) = parse_ok("\\title Hello World\n");
        assert_eq!(doc.items.len(), 1);
        match &doc.items[0] {
            Item::Directive { key, value, .. } => {
                assert_eq!(rodeo.resolve(key), "title");
                assert_eq!(rodeo.resolve(value), "Hello World");
            }
            other => panic!("expected Directive, got {other:?}"),
        }
    }

    #[test]
    fn text_paragraph() {
        let (doc, rodeo) = parse_ok("Hello world!\n");
        assert_eq!(doc.items.len(), 1);
        match &doc.items[0] {
            Item::Text { text, .. } => {
                assert_eq!(rodeo.resolve(text), "Hello world!");
            }
            other => panic!("expected Text, got {other:?}"),
        }
    }

    #[test]
    fn simple_escape_expr() {
        let (doc, rodeo) = parse_ok("\\(foo 1 \"bar\")\n");
        assert_eq!(doc.items.len(), 1);
        match &doc.items[0] {
            Item::Expr(Expr::List { elements, .. }) => {
                assert_eq!(elements.len(), 3);
                match &elements[0] {
                    Expr::Symbol { name, .. } => assert_eq!(rodeo.resolve(name), "foo"),
                    other => panic!("expected Symbol, got {other:?}"),
                }
                match &elements[1] {
                    Expr::Int { value, .. } => assert_eq!(*value, 1),
                    other => panic!("expected Int, got {other:?}"),
                }
                match &elements[2] {
                    Expr::Str { value, .. } => assert_eq!(rodeo.resolve(value), "bar"),
                    other => panic!("expected Str, got {other:?}"),
                }
            }
            other => panic!("expected Expr(List), got {other:?}"),
        }
    }

    #[test]
    fn nested_lists() {
        let (doc, rodeo) = parse_ok("\\(a (b c))\n");
        assert_eq!(doc.items.len(), 1);
        match &doc.items[0] {
            Item::Expr(Expr::List { elements, .. }) => {
                assert_eq!(elements.len(), 2);
                match &elements[0] {
                    Expr::Symbol { name, .. } => assert_eq!(rodeo.resolve(name), "a"),
                    other => panic!("expected Symbol, got {other:?}"),
                }
                match &elements[1] {
                    Expr::List {
                        elements: inner, ..
                    } => {
                        assert_eq!(inner.len(), 2);
                    }
                    other => panic!("expected inner List, got {other:?}"),
                }
            }
            other => panic!("expected Expr(List), got {other:?}"),
        }
    }

    #[test]
    fn quote_shorthand() {
        let (doc, _) = parse_ok("\\('(a b))\n");
        match &doc.items[0] {
            Item::Expr(Expr::List { elements, .. }) => {
                assert!(matches!(&elements[0], Expr::Quote { .. }));
            }
            other => panic!("expected Expr(List), got {other:?}"),
        }
    }

    #[test]
    fn minimal_tnd() {
        let src = "\\title A minimal example\n\\date 2026-2-27\n\nHello world!\n\n\\(concat (map '(a b c) (lambda (x) (symbol->string x))))\n";
        let (doc, rodeo) = parse_ok(src);
        // directives + text + expression
        assert_eq!(doc.items.len(), 4); // title, date, text, expr
        match &doc.items[0] {
            Item::Directive { key, .. } => assert_eq!(rodeo.resolve(key), "title"),
            other => panic!("expected Directive, got {other:?}"),
        }
        match &doc.items[1] {
            Item::Directive { key, .. } => assert_eq!(rodeo.resolve(key), "date"),
            other => panic!("expected Directive, got {other:?}"),
        }
        assert!(matches!(&doc.items[2], Item::Text { .. }));
        assert!(matches!(&doc.items[3], Item::Expr(Expr::List { .. })));
    }

    #[test]
    fn stray_rparen_at_document_level() {
        // The lexer treats `)` in document mode as plain text, so a stray
        // `)` after `\(foo)` becomes a Text token — no parse error.
        let (doc, errors, _) = parse_with_errors("\\(foo)\n)\n");
        assert_eq!(doc.items.len(), 2); // Expr + Text
        assert!(errors.is_empty());
    }

    #[test]
    fn unclosed_escape_expr() {
        let (doc, errors, _) = parse_with_errors("\\(foo bar");
        assert_eq!(doc.items.len(), 1);
        assert!(matches!(&doc.items[0], Item::Expr(Expr::List { .. })));
        assert!(!errors.is_empty());
    }

    #[test]
    fn unclosed_nested_paren() {
        let (doc, errors, _) = parse_with_errors("\\(a (b c)\n");
        // The inner (b c) closes, but the outer `\(` never gets its `)`.
        assert_eq!(doc.items.len(), 1);
        assert!(!errors.is_empty());
    }

    #[test]
    fn recovery_preserves_later_items() {
        let src = "\\title Before\n\\(oops\n\\date After\n";
        let (doc, errors, rodeo) = parse_with_errors(src);
        // The broken expression should still allow the later directive to parse.
        // Because the lexer will re-enter document mode after unbalanced parens
        // are exhausted, the exact recovery depends on lexer behaviour — but
        // we should get *some* items and at least one error.
        assert!(!doc.items.is_empty());
        assert!(!errors.is_empty());
        // The "Before" directive should survive.
        match &doc.items[0] {
            Item::Directive { key, .. } => assert_eq!(rodeo.resolve(key), "title"),
            other => panic!("expected Directive, got {other:?}"),
        }
    }
}
