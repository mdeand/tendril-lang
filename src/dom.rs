// Document object model — the structured output the emitters consume.
//
// `Node` variants map to semantic document elements (links, headings, etc.).
// `Dom` is the top-level container: directive-derived properties plus a
// sequence of content blocks in document order.

use std::collections::HashMap;
use std::fmt;

/// A DOM node produced by document-aware builtins.
#[derive(Debug, Clone)]
pub enum Node {
    /// `(link url text)` → `<a href=…>…</a>`
    Link {
        url: String,
        text: String,
    },
    /// `(image url alt)` → `<img src=… alt=…>`
    Image {
        url: String,
        alt: String,
    },
    /// `(heading level text)` → `<h1>`…`<h6>`
    Heading {
        level: i64,
        text: String,
    },
    /// `(bold text)` / `(italic text)` / `(code text)`
    Bold(String),
    Italic(String),
    Code(String),
    /// `(list items…)` → `<ul><li>…</li>…</ul>`
    List(Vec<String>),
    /// `(include path)` — resolved at eval time.  The content string is the
    /// raw file contents (or an error message if the file can't be read).
    Include {
        path: String,
        content: String,
    },
    /// `(import path)` — like include but evaluates the imported document
    /// and merges its properties into the current one.
    Import {
        path: String,
    },
}

impl fmt::Display for Node {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Node::Link { url, text } => write!(f, "[{text}]({url})"),
            Node::Image { url, alt } => write!(f, "![{alt}]({url})"),
            Node::Heading { level, text } => {
                for _ in 0..*level {
                    write!(f, "#")?;
                }
                write!(f, " {text}")
            }
            Node::Bold(t) => write!(f, "**{t}**"),
            Node::Italic(t) => write!(f, "*{t}*"),
            Node::Code(t) => write!(f, "`{t}`"),
            Node::List(items) => {
                for item in items {
                    writeln!(f, "- {item}")?;
                }
                Ok(())
            }
            Node::Include { content, .. } => write!(f, "{content}"),
            Node::Import { path } => write!(f, "<import:{path}>"),
        }
    }
}

/// Document object model — the output of evaluation.
#[derive(Debug, Clone)]
pub struct Dom {
    /// Directive-derived properties (title, date, author, …).
    pub properties: HashMap<String, String>,
    /// Sequence of content blocks in document order.
    pub body: Vec<Block>,
    /// The kind of source file that produced this DOM.
    pub kind: FileKind,
}

/// Content blocks in the document body.
#[derive(Debug, Clone)]
pub enum Block {
    Text(String),
    ExprValue(crate::eval::Value),
}

impl Dom {
    pub fn new() -> Self {
        Self {
            properties: HashMap::new(),
            body: Vec::new(),
            kind: FileKind::Page,
        }
    }

    /// Create a DOM for a definition-only (`.tns`) file.
    pub fn definitions() -> Self {
        Self {
            properties: HashMap::new(),
            body: Vec::new(),
            kind: FileKind::Definitions,
        }
    }
}

impl Default for Dom {
    fn default() -> Self {
        Self::new()
    }
}

/// Distinguishes page files (`.tnd`) from definition-only files (`.tns`).
///
/// A `Definitions` file contains only `define` forms and type annotations.
/// It emits no output — it exists purely to share bindings across files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    /// A regular renderable page (`.tnd`).
    Page,
    /// A definitions-only utility file (`.tns`).
    Definitions,
}

impl FileKind {
    /// Infer `FileKind` from a file extension.
    pub fn from_extension(ext: &str) -> Self {
        match ext {
            "tns" => FileKind::Definitions,
            _ => FileKind::Page,
        }
    }

    /// Whether this file kind produces rendered output.
    pub fn emits_output(&self) -> bool {
        matches!(self, FileKind::Page)
    }
}
