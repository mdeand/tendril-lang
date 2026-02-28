// HTML emitter.
//
// Renders a `Dom` to a standalone HTML page with inline reading-optimised CSS.
// Definition-only files (`.tns`) produce no output.

use crate::dom::{Block, Dom, FileKind, Node};
use crate::eval::Value;

/// Render a `Dom` to a complete HTML page string.
///
/// Returns `None` for definition-only files that should not produce output.
pub fn render(dom: &Dom) -> Option<String> {
    if dom.kind == FileKind::Definitions {
        return None;
    }

    let title = dom.properties.get("title").cloned().unwrap_or_default();
    let language = dom
        .properties
        .get("language")
        .cloned()
        .unwrap_or_else(|| "en".into());

    let mut body = String::new();
    render_body(&dom.body, &mut body);

    let meta = render_meta(dom);

    Some(format!(
        r#"<!DOCTYPE html>
<html lang="{lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
{meta}<title>{title}</title>
<style>
{css}
</style>
</head>
<body>
<article>
{body}</article>
</body>
</html>
"#,
        lang = escape(&language),
        title = escape(&title),
        meta = meta,
        css = READING_CSS,
        body = body,
    ))
}

/// Render only the inner body HTML (no `<html>` wrapper).
pub fn render_fragment(dom: &Dom) -> String {
    let mut out = String::new();
    render_body(&dom.body, &mut out);
    out
}

fn render_meta(dom: &Dom) -> String {
    let mut meta = String::new();

    if let Some(author) = dom.properties.get("author") {
        meta.push_str(&format!(
            "<meta name=\"author\" content=\"{}\">\n",
            escape(author)
        ));
    }
    if let Some(desc) = dom.properties.get("description") {
        meta.push_str(&format!(
            "<meta name=\"description\" content=\"{}\">\n",
            escape(desc)
        ));
    }
    if let Some(date) = dom.properties.get("date") {
        meta.push_str(&format!(
            "<meta name=\"date\" content=\"{}\">\n",
            escape(date)
        ));
    }

    meta
}

fn render_body(blocks: &[Block], out: &mut String) {
    for block in blocks {
        match block {
            Block::Text(text) => {
                render_text(text, out);
            }
            Block::ExprValue(value) => {
                render_value(value, out);
            }
        }
    }
}

/// Render a text block.  Paragraphs are separated by blank lines.
fn render_text(text: &str, out: &mut String) {
    let paragraphs: Vec<&str> = text.split("\n\n").collect();
    for para in &paragraphs {
        let trimmed = para.trim();
        if trimmed.is_empty() {
            continue;
        }
        out.push_str("<p>");
        out.push_str(&escape(trimmed));
        out.push_str("</p>\n");
    }
}

fn render_value(value: &Value, out: &mut String) {
    match value {
        Value::Node(node) => render_node(node, out),
        Value::Str(s) => {
            out.push_str("<span>");
            out.push_str(&escape(s));
            out.push_str("</span>");
        }
        Value::Int(n) => {
            out.push_str("<span>");
            out.push_str(&n.to_string());
            out.push_str("</span>");
        }
        Value::Float(n) => {
            out.push_str("<span>");
            out.push_str(&n.to_string());
            out.push_str("</span>");
        }
        Value::Bool(b) => {
            out.push_str("<span>");
            out.push_str(if *b { "true" } else { "false" });
            out.push_str("</span>");
        }
        Value::List(items) => {
            for item in items {
                render_value(item, out);
            }
        }
        Value::Error => {
            out.push_str("<span class=\"error\">[error]</span>");
        }
        _ => {
            out.push_str(&escape(&value.to_string()));
        }
    }
}

fn render_node(node: &Node, out: &mut String) {
    match node {
        Node::Heading { level, text } => {
            let tag = format!("h{}", level.clamp(&1, &6));
            out.push_str(&format!("<{tag}>{}</{tag}>\n", escape(text)));
        }
        Node::Bold(text) => {
            out.push_str("<strong>");
            out.push_str(&escape(text));
            out.push_str("</strong>");
        }
        Node::Italic(text) => {
            out.push_str("<em>");
            out.push_str(&escape(text));
            out.push_str("</em>");
        }
        Node::Code(text) => {
            out.push_str("<code>");
            out.push_str(&escape(text));
            out.push_str("</code>");
        }
        Node::Link { url, text } => {
            out.push_str(&format!("<a href=\"{}\">{}</a>", escape(url), escape(text)));
        }
        Node::Image { url, alt } => {
            out.push_str(&format!(
                "<img src=\"{}\" alt=\"{}\">",
                escape(url),
                escape(alt)
            ));
        }
        Node::List(items) => {
            out.push_str("<ul>\n");
            for item in items {
                out.push_str("<li>");
                out.push_str(&escape(item));
                out.push_str("</li>\n");
            }
            out.push_str("</ul>\n");
        }
        Node::Include { content, .. } => {
            out.push_str("<pre>");
            out.push_str(&escape(content));
            out.push_str("</pre>\n");
        }
        Node::Import { path } => {
            out.push_str(&format!("<!-- import: {} -->\n", escape(path)));
        }
    }
}

/// Minimal HTML escaping.
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Reading-optimised CSS embedded in every page.
const READING_CSS: &str = r#"
:root {
    --font-body: "Iowan Old Style", "Palatino Linotype", Palatino, Georgia,
                 "Times New Roman", serif;
    --font-mono: "SFMono-Regular", Consolas, "Liberation Mono", Menlo, monospace;
    --color-bg: #fffff8;
    --color-fg: #111;
    --color-muted: #555;
    --color-link: #1a5276;
    --color-code-bg: #f5f2eb;
    --color-border: #ddd;
    --measure: 65ch;
}

@media (prefers-color-scheme: dark) {
    :root {
        --color-bg: #1a1a1a;
        --color-fg: #e0ddd5;
        --color-muted: #aaa;
        --color-link: #7cb9e8;
        --color-code-bg: #2a2a28;
        --color-border: #444;
    }
}

*, *::before, *::after { box-sizing: border-box; }

html {
    font-size: 18px;
    -webkit-font-smoothing: antialiased;
    text-rendering: optimizeLegibility;
}

body {
    font-family: var(--font-body);
    color: var(--color-fg);
    background: var(--color-bg);
    line-height: 1.6;
    margin: 0;
    padding: 2rem 1rem;
}

article {
    max-width: var(--measure);
    margin: 0 auto;
}

h1, h2, h3, h4, h5, h6 {
    line-height: 1.25;
    margin-top: 1.5em;
    margin-bottom: 0.5em;
}

h1 { font-size: 2rem; }
h2 { font-size: 1.5rem; }
h3 { font-size: 1.25rem; }

p {
    margin-top: 0;
    margin-bottom: 1em;
    hyphens: auto;
}

a {
    color: var(--color-link);
    text-decoration: underline;
    text-decoration-thickness: 1px;
    text-underline-offset: 2px;
}
a:hover { text-decoration-thickness: 2px; }

code {
    font-family: var(--font-mono);
    font-size: 0.85em;
    background: var(--color-code-bg);
    padding: 0.15em 0.3em;
    border-radius: 3px;
}

pre {
    font-family: var(--font-mono);
    font-size: 0.85em;
    background: var(--color-code-bg);
    padding: 1em;
    border-radius: 4px;
    overflow-x: auto;
    line-height: 1.5;
}
pre code {
    background: none;
    padding: 0;
}

img {
    max-width: 100%;
    height: auto;
    display: block;
    margin: 1em 0;
}

ul, ol {
    padding-left: 1.5em;
    margin-bottom: 1em;
}
li { margin-bottom: 0.25em; }

strong { font-weight: 700; }
em { font-style: italic; }

.error {
    color: #c0392b;
    font-weight: bold;
}
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dom::Dom;

    #[test]
    fn empty_page_renders() {
        let dom = Dom::new();
        let html = render(&dom).unwrap();
        assert!(html.contains("<!DOCTYPE html>"));
        assert!(html.contains("<article>"));
    }

    #[test]
    fn definition_file_produces_none() {
        let dom = Dom::definitions();
        assert!(render(&dom).is_none());
    }

    #[test]
    fn title_in_output() {
        let mut dom = Dom::new();
        dom.properties.insert("title".into(), "Test Page".into());
        let html = render(&dom).unwrap();
        assert!(html.contains("<title>Test Page</title>"));
    }

    #[test]
    fn text_becomes_paragraph() {
        let mut dom = Dom::new();
        dom.body.push(Block::Text("Hello world!".into()));
        let html = render(&dom).unwrap();
        assert!(html.contains("<p>Hello world!</p>"));
    }

    #[test]
    fn node_heading_renders() {
        let mut dom = Dom::new();
        dom.body.push(Block::ExprValue(Value::Node(Node::Heading {
            level: 2,
            text: "Section".into(),
        })));
        let html = render(&dom).unwrap();
        assert!(html.contains("<h2>Section</h2>"));
    }

    #[test]
    fn node_link_renders() {
        let mut dom = Dom::new();
        dom.body.push(Block::ExprValue(Value::Node(Node::Link {
            url: "https://example.com".into(),
            text: "Example".into(),
        })));
        let html = render(&dom).unwrap();
        assert!(html.contains("<a href=\"https://example.com\">Example</a>"));
    }

    #[test]
    fn node_bold_italic_code() {
        let mut dom = Dom::new();
        dom.body
            .push(Block::ExprValue(Value::Node(Node::Bold("b".into()))));
        dom.body
            .push(Block::ExprValue(Value::Node(Node::Italic("i".into()))));
        dom.body
            .push(Block::ExprValue(Value::Node(Node::Code("c".into()))));
        let html = render(&dom).unwrap();
        assert!(html.contains("<strong>b</strong>"));
        assert!(html.contains("<em>i</em>"));
        assert!(html.contains("<code>c</code>"));
    }

    #[test]
    fn node_list_renders() {
        let mut dom = Dom::new();
        dom.body.push(Block::ExprValue(Value::Node(Node::List(vec![
            "one".into(),
            "two".into(),
        ]))));
        let html = render(&dom).unwrap();
        assert!(html.contains("<ul>"));
        assert!(html.contains("<li>one</li>"));
        assert!(html.contains("<li>two</li>"));
    }

    #[test]
    fn node_image_renders() {
        let mut dom = Dom::new();
        dom.body.push(Block::ExprValue(Value::Node(Node::Image {
            url: "photo.jpg".into(),
            alt: "A photo".into(),
        })));
        let html = render(&dom).unwrap();
        assert!(html.contains("<img src=\"photo.jpg\" alt=\"A photo\">"));
    }

    #[test]
    fn html_escaping() {
        let mut dom = Dom::new();
        dom.body
            .push(Block::Text("<script>alert('xss')</script>".into()));
        let html = render(&dom).unwrap();
        assert!(!html.contains("<script>"));
        assert!(html.contains("&lt;script&gt;"));
    }

    #[test]
    fn includes_reading_css() {
        let dom = Dom::new();
        let html = render(&dom).unwrap();
        assert!(html.contains("var(--measure)"));
        assert!(html.contains("prefers-color-scheme: dark"));
    }

    #[test]
    fn full_pipeline_render() {
        use crate::lex::Lexer;
        use crate::{eval, lower, parse};

        let src = "\\title Hello\n\\date 2026-02-28\n\nWelcome to Tendril.\n\n\\(heading 1 \"Main Title\")\n\\(bold \"important\")\n";
        let lexer = Lexer::new(src);
        let (tokens, _, rodeo) = lexer.tokenise();
        let (cst, _) = parse::parse(tokens);
        let (ast, _) = lower::lower(&cst, &rodeo);
        let (dom, _) = eval::eval_document(&ast, &rodeo);
        let html = render(&dom).unwrap();
        assert!(html.contains("<title>Hello</title>"));
        assert!(html.contains("<p>Welcome to Tendril.</p>"));
        assert!(html.contains("<h1>Main Title</h1>"));
        assert!(html.contains("<strong>important</strong>"));
    }
}
