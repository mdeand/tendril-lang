//! Lexer for Tendril source.  Supports two nested modes:
//! document (plain text with `\` escapes) and expression (Lisp-style
//! s-expressions).  Identifiers and strings are interned in a `lasso::Rodeo`.

use lasso::{Rodeo, Spur};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    DirectiveKey(Spur),
    DirectiveValue(Spur),
    Text(Spur),

    EscapeOpen,
    LParen,
    RParen,
    Quote,

    Symbol(Spur),
    Str(Spur),
    Int(i64),
    Float(f64),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Spanned {
    pub token: Token,
    pub span: Span,
}

impl Spanned {
    fn new(token: Token, start: usize, end: usize) -> Self {
        Self {
            token,
            span: Span::new(start, end),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LexError {
    UnterminatedString(Span),
    InvalidEscape { ch: char, span: Span },
    UnexpectedChar { ch: char, span: Span },
}

impl std::fmt::Display for LexError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LexError::UnterminatedString(s) => {
                write!(f, "unterminated string starting at byte {}", s.start)
            }
            LexError::InvalidEscape { ch, span } => {
                write!(
                    f,
                    "invalid escape sequence '\\{}' at byte {}",
                    ch, span.start
                )
            }
            LexError::UnexpectedChar { ch, span } => {
                write!(f, "unexpected character '{}' at byte {}", ch, span.start)
            }
        }
    }
}

/// Lex mode stack entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Document,
    /// Carries the current parenthesis nesting depth (>= 1 while inside `\(`).
    Expr(usize),
    /// Definition-only file: all content is expressions, no document wrapper.
    /// Carries the current parenthesis nesting depth.
    Definitions(usize),
}

pub struct Lexer<'src> {
    src: &'src str,
    pos: usize,
    mode: Mode,
    pub rodeo: Rodeo,
    /// One-slot buffer for the directive value token emitted after its key.
    pending: Option<Spanned>,
}

impl<'src> Lexer<'src> {
    pub fn new(src: &'src str) -> Self {
        Self {
            src,
            pos: 0,
            mode: Mode::Document,
            rodeo: Rodeo::new(),
            pending: None,
        }
    }

    /// Create a lexer for definition-only (`.tns`) files.
    /// The entire content is treated as s-expressions without needing `\` escapes.
    pub fn new_definitions(src: &'src str) -> Self {
        Self {
            src,
            pos: 0,
            mode: Mode::Definitions(0),
            rodeo: Rodeo::new(),
            pending: None,
        }
    }

    fn remaining(&self) -> &'src str {
        &self.src[self.pos..]
    }

    fn peek(&self) -> Option<char> {
        self.remaining().chars().next()
    }

    fn peek2(&self) -> Option<char> {
        let mut chars = self.remaining().chars();
        chars.next();
        chars.next()
    }

    fn advance(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += ch.len_utf8();
        Some(ch)
    }

    fn advance_while(&mut self, mut pred: impl FnMut(char) -> bool) {
        while self.peek().is_some_and(&mut pred) {
            self.advance();
        }
    }

    fn intern(&mut self, s: &str) -> Spur {
        self.rodeo.get_or_intern(s)
    }

    pub fn tokenise(mut self) -> (Vec<Spanned>, Vec<LexError>, Rodeo) {
        let mut tokens = Vec::new();
        let mut errors = Vec::new();
        while self.pos < self.src.len() || self.pending.is_some() {
            match self.next_token() {
                Ok(Some(tok)) => tokens.push(tok),
                Ok(None) => {
                    // `text_paragraph` can return None after skipping blank
                    // lines when a `\` follows.  Only stop when truly at EOF.
                    if self.pos >= self.src.len() && self.pending.is_none() {
                        break;
                    }
                }
                Err(e) => errors.push(e),
            }
        }
        (tokens, errors, self.rodeo)
    }

    fn next_token(&mut self) -> Result<Option<Spanned>, LexError> {
        // Drain any queued token (e.g. directive value) before scanning.
        if let Some(tok) = self.pending.take() {
            return Ok(Some(tok));
        }
        match self.mode {
            Mode::Document => self.doc_token(),
            Mode::Expr(depth) => self.expr_token(depth),
            Mode::Definitions(depth) => self.definitions_token(depth),
        }
    }

    fn doc_token(&mut self) -> Result<Option<Spanned>, LexError> {
        if self.pos >= self.src.len() {
            return Ok(None);
        }

        if self.peek() == Some('\\') {
            if self.peek2() == Some('(') {
                let start = self.pos;
                self.advance(); // '\'
                self.advance(); // '('
                self.mode = Mode::Expr(1);
                return Ok(Some(Spanned::new(Token::EscapeOpen, start, self.pos)));
            }

            return self.directive();
        }

        self.text_paragraph()
    }

    fn directive(&mut self) -> Result<Option<Spanned>, LexError> {
        let key_start = self.pos;
        self.advance(); // consume '\'

        // Collect the identifier.
        let ident_start = self.pos;
        self.advance_while(|c| c.is_alphanumeric() || c == '-' || c == '_');
        let ident = &self.src[ident_start..self.pos];
        let key = self.intern(ident);
        let key_end = self.pos;

        self.advance_while(|c| c == ' ' || c == '\t');
        let val_start = self.pos;
        self.advance_while(|c| c != '\n');
        let val_text = self.src[val_start..self.pos].trim_end();
        let value_spur = self.intern(val_text);

        if self.peek() == Some('\n') {
            self.advance();
        }

        self.pending = Some(Spanned::new(
            Token::DirectiveValue(value_spur),
            val_start,
            self.pos,
        ));
        Ok(Some(Spanned::new(
            Token::DirectiveKey(key),
            key_start,
            key_end,
        )))
    }

    fn text_paragraph(&mut self) -> Result<Option<Spanned>, LexError> {
        while self.peek() == Some('\n') {
            self.advance();
        }
        if self.pos >= self.src.len() {
            return Ok(None);
        }

        let start = self.pos;
        loop {
            self.advance_while(|c| c != '\n' && c != '\\');
            if self.peek() == Some('\\') {
                break;
            }
            if self.peek() == Some('\n') {
                self.advance();
                if self.peek() == Some('\n') {
                    break;
                }
                if self.peek() == Some('\\') {
                    break;
                }
            } else {
                break;
            }
        }

        let text = self.src[start..self.pos].trim();
        if text.is_empty() {
            return Ok(None);
        }
        let spur = self.intern(text);
        Ok(Some(Spanned::new(Token::Text(spur), start, self.pos)))
    }

    fn expr_token(&mut self, depth: usize) -> Result<Option<Spanned>, LexError> {
        self.advance_while(|c| c.is_ascii_whitespace());

        if self.pos >= self.src.len() {
            return Ok(None);
        }

        let start = self.pos;
        let ch = match self.advance() {
            Some(c) => c,
            None => return Ok(None),
        };

        match ch {
            '(' => {
                self.mode = Mode::Expr(depth + 1);
                Ok(Some(Spanned::new(Token::LParen, start, self.pos)))
            }
            ')' => {
                if depth <= 1 {
                    self.mode = Mode::Document;
                } else {
                    self.mode = Mode::Expr(depth - 1);
                }
                Ok(Some(Spanned::new(Token::RParen, start, self.pos)))
            }
            '\'' => Ok(Some(Spanned::new(Token::Quote, start, self.pos))),
            '"' => self.lex_string(start),
            ';' => {
                self.advance_while(|c| c != '\n');
                self.expr_token(depth)
            }
            c if c.is_ascii_digit()
                || (c == '-' && self.peek().is_some_and(|p| p.is_ascii_digit())) =>
            {
                self.lex_number(start, c)
            }
            c if is_symbol_start(c) => self.lex_symbol(start),
            c => Err(LexError::UnexpectedChar {
                ch: c,
                span: Span::new(start, self.pos),
            }),
        }
    }

    /// Token scanner for definition-only (`.tns`) files.
    ///
    /// Behaves like `expr_token` but:
    /// - At depth 0, emits `EscapeOpen` + `LParen` when hitting `(`, so the
    ///   parser sees each top-level form as a `\(…)` expression item.
    /// - Closing `)` at depth 1 returns to depth 0 (not to Document mode).
    fn definitions_token(&mut self, depth: usize) -> Result<Option<Spanned>, LexError> {
        self.advance_while(|c| c.is_ascii_whitespace());

        if self.pos >= self.src.len() {
            return Ok(None);
        }

        // Skip comments.
        if self.peek() == Some(';') {
            self.advance_while(|c| c != '\n');
            return self.definitions_token(depth);
        }

        let start = self.pos;
        let ch = match self.advance() {
            Some(c) => c,
            None => return Ok(None),
        };

        match ch {
            '(' if depth == 0 => {
                // Top-level form: emit EscapeOpen so the parser sees it as
                // an expression item (the `\(` that parse_escape_expr expects).
                // parse_escape_expr will read the contents until the matching `)`.
                self.mode = Mode::Definitions(1);
                Ok(Some(Spanned::new(Token::EscapeOpen, start, self.pos)))
            }
            '(' => {
                self.mode = Mode::Definitions(depth + 1);
                Ok(Some(Spanned::new(Token::LParen, start, self.pos)))
            }
            ')' => {
                let new_depth = depth.saturating_sub(1);
                self.mode = Mode::Definitions(new_depth);
                Ok(Some(Spanned::new(Token::RParen, start, self.pos)))
            }
            '\'' => Ok(Some(Spanned::new(Token::Quote, start, self.pos))),
            '"' => self.lex_string(start),
            ';' => {
                self.advance_while(|c| c != '\n');
                self.definitions_token(depth)
            }
            c if c.is_ascii_digit()
                || (c == '-' && self.peek().is_some_and(|p| p.is_ascii_digit())) =>
            {
                self.lex_number(start, c)
            }
            c if is_symbol_start(c) => self.lex_symbol(start),
            c => Err(LexError::UnexpectedChar {
                ch: c,
                span: Span::new(start, self.pos),
            }),
        }
    }
    fn lex_symbol(&mut self, start: usize) -> Result<Option<Spanned>, LexError> {
        self.advance_while(is_symbol_continue);
        let text = &self.src[start..self.pos];
        let spur = self.intern(text);
        Ok(Some(Spanned::new(Token::Symbol(spur), start, self.pos)))
    }

    fn lex_string(&mut self, open: usize) -> Result<Option<Spanned>, LexError> {
        let mut buf = String::new();
        loop {
            match self.advance() {
                None => return Err(LexError::UnterminatedString(Span::new(open, self.pos))),
                Some('"') => break,
                Some('\\') => {
                    let esc_start = self.pos - 1;
                    match self.advance() {
                        Some('n') => buf.push('\n'),
                        Some('t') => buf.push('\t'),
                        Some('r') => buf.push('\r'),
                        Some('\\') => buf.push('\\'),
                        Some('"') => buf.push('"'),
                        Some(c) => {
                            return Err(LexError::InvalidEscape {
                                ch: c,
                                span: Span::new(esc_start, self.pos),
                            });
                        }
                        None => {
                            return Err(LexError::UnterminatedString(Span::new(open, self.pos)));
                        }
                    }
                }
                Some(c) => buf.push(c),
            }
        }
        let spur = self.rodeo.get_or_intern(buf.as_str());
        Ok(Some(Spanned::new(Token::Str(spur), open, self.pos)))
    }

    fn lex_number(&mut self, start: usize, first: char) -> Result<Option<Spanned>, LexError> {
        let _ = first;
        self.advance_while(|c| c.is_ascii_digit());
        let is_float = self.peek() == Some('.');
        if is_float {
            self.advance(); // '.'
            self.advance_while(|c| c.is_ascii_digit());
        }
        let text = &self.src[start..self.pos];
        if is_float {
            let value: f64 = text.parse().unwrap_or(0.0);
            Ok(Some(Spanned::new(Token::Float(value), start, self.pos)))
        } else {
            let value: i64 = text.parse().unwrap_or(0);
            Ok(Some(Spanned::new(Token::Int(value), start, self.pos)))
        }
    }
}

fn is_symbol_start(c: char) -> bool {
    c.is_alphabetic()
        || matches!(
            c,
            '_' | '+'
                | '-'
                | '*'
                | '/'
                | '='
                | '<'
                | '>'
                | '!'
                | '?'
                | '&'
                | '%'
                | '^'
                | '~'
                | '@'
                | ':'
        )
}

fn is_symbol_continue(c: char) -> bool {
    is_symbol_start(c) || c.is_ascii_digit() || c == '\'' || c == '.'
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lex(src: &str) -> Vec<Token> {
        let lexer = Lexer::new(src);
        let (tokens, errors, _) = lexer.tokenise();
        assert!(errors.is_empty(), "unexpected lex errors: {:?}", errors);
        tokens.into_iter().map(|s| s.token).collect()
    }

    #[test]
    fn directive_key_value() {
        let tokens = lex("\\title Hello World\n");
        assert!(matches!(tokens[0], Token::DirectiveKey(_)));
        assert!(matches!(tokens[1], Token::DirectiveValue(_)));
    }

    #[test]
    fn plain_text() {
        let tokens = lex("Hello world!\n");
        assert!(matches!(tokens[0], Token::Text(_)));
    }

    #[test]
    fn escape_expression() {
        let tokens = lex("\\(foo bar)\n");
        assert_eq!(tokens[0], Token::EscapeOpen);
        assert!(matches!(tokens[1], Token::Symbol(_))); // foo
        assert!(matches!(tokens[2], Token::Symbol(_))); // bar
        assert_eq!(tokens[3], Token::RParen);
    }

    #[test]
    fn quoted_list() {
        let tokens = lex("\\('(a b c))\n");
        assert_eq!(tokens[0], Token::EscapeOpen);
        assert_eq!(tokens[1], Token::Quote);
        assert_eq!(tokens[2], Token::LParen);
        assert!(matches!(tokens[3], Token::Symbol(_))); // a
        assert!(matches!(tokens[4], Token::Symbol(_))); // b
        assert!(matches!(tokens[5], Token::Symbol(_))); // c
        assert_eq!(tokens[6], Token::RParen);
        assert_eq!(tokens[7], Token::RParen);
    }

    #[test]
    fn string_literal() {
        let tokens = lex("\\(\"hello\\nworld\")\n");
        assert_eq!(tokens[0], Token::EscapeOpen);
        assert!(matches!(tokens[1], Token::Str(_)));
        assert_eq!(tokens[2], Token::RParen);
    }

    #[test]
    fn numbers() {
        let tokens = lex("\\(+ 1 2.5)\n");
        assert_eq!(tokens[0], Token::EscapeOpen);
        assert!(matches!(tokens[1], Token::Symbol(_))); // +
        assert_eq!(tokens[2], Token::Int(1));
        assert_eq!(tokens[3], Token::Float(2.5));
        assert_eq!(tokens[4], Token::RParen);
    }

    #[test]
    fn minimal_tnd() {
        let src = "\\title A minimal example\n\\date 2026-2-27\n\nHello world!\n";
        let lexer = Lexer::new(src);
        let (tokens, errors, rodeo) = lexer.tokenise();
        assert!(errors.is_empty());
        // DirectiveKey("title"), DirectiveValue("A minimal example"),
        // DirectiveKey("date"),  DirectiveValue("2026-2-27"),
        // Text("Hello world!")
        assert!(matches!(tokens[0].token, Token::DirectiveKey(_)));
        assert_eq!(
            rodeo.resolve(&match &tokens[0].token {
                Token::DirectiveKey(s) => *s,
                _ => panic!(),
            }),
            "title"
        );
        assert!(matches!(tokens[1].token, Token::DirectiveValue(_)));
        assert!(matches!(tokens[4].token, Token::Text(_)));
    }
}
